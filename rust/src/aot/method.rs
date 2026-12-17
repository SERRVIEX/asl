use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::ops::Range;

use crate::aot::flow::{Block, Flow, END, GO};
use crate::forge::forge_cells::{ForgeCell, ForgeCells};
use crate::forge::forge_compiled::ForgeCompiled;
use crate::forge::forge_handlers::{ForgeHandlers, Handler, HandlerKind};
use crate::forge::forge_instruction::ForgeInstruction;
use crate::forge::forge_library::ForgeLibrary;
use crate::forge::forge_module::ForgeModule;
use crate::forge::forge_runtime::{ForgeCallSite, ForgeCallee, ForgeStack};

// One instruction as the writer sees it: the words it reads and writes, and where it goes
#[derive(Clone, Default)]
struct Step {
    handler: Handler,
    a: usize,
    b: i32,
    c: i32,
    d: i32,
    bits: u64,
    taken: Option<usize>,
    not_taken: Option<usize>,
    uses: Vec<usize>,
    writes: Vec<usize>,
    arguments: Vec<usize>,
    r#virtual: bool,

    // The number of the function a direct call calls (ForgeCallee::number)
    callee: u32,
    function: &'static str,
    cases: Vec<(i64, usize)>,

    // The words of the struct a struct instruction copies or zeroes, from its pointer on
    data: Range<usize>,

    // Where each of them is in memory, of one that copies them between the frame and there
    places: Vec<i32>,
}

impl Step {
    unsafe fn read(code: *mut ForgeInstruction, i: usize) -> Step {
        use HandlerKind::*;
        let ip = code.add(i);
        let place = |target: *mut ForgeInstruction| (!target.is_null()).then(|| target.offset_from(code) as usize);
        let handler = ForgeHandlers::of((*ip).handler);
        let (a, b, c, d) = ((*ip).a as usize, (*ip).b as usize, (*ip).c as usize, (*ip).d as usize);
        let mut step = Step {
            handler,
            a,
            b: (*ip).b,
            c: (*ip).c,
            d: (*ip).d,
            bits: (*ip).real(),
            taken: place((*ip).taken),
            not_taken: place((*ip).not_taken),
            ..Step::default()
        };
        let count = match handler.kind {
            FrameStruct | FrameStructLocal => b,
            LoadWords => d,
            SaveWords | CopyWords => c,
            _ => 0,
        };
        step.data = 1..1 + count;
        if matches!(handler.kind, LoadWords | SaveWords) {
            step.places = ForgeCompiled::places(ip, handler.kind).to_vec();
        }

        let data = |at: usize| step.data.clone().map(move |word| at + word);
        let (uses, writes): (Vec<usize>, Vec<usize>) = match handler.kind {
            Int | IntChecked | Real | CompareInt | CompareReal | AndNeg | AndNot | LoadElement | LoadArrayField | LoadArrayFieldReal
            | LoadArrayCell | LoadArrayInside | LoadArrayInsideReal | ElementStruct => {
                (vec![b, c], vec![a])
            }
            IntK | RealK | CompareIntK | CompareRealK | Copy | CopyReal | Negate | NegateReal | IntToReal | IntToSingle | RealToInt | ToBool
            | NotBool | Complement | NewArray | ArrayLength | LoadField | LoadFieldReal | LoadCell | LoadAt | LoadAtReal
            | LoadAtCell => (vec![b], vec![a]),
            RealLeft | RealRight | IntLeft | IntRight => (vec![b, c, d], vec![a]),
            BranchInt | BranchReal => (vec![b, c], vec![]),
            BranchIntK | BranchRealK | ThrowOut | ThrowTo => (vec![b], vec![]),
            BranchIf | Return => (vec![a], vec![]),
            Plain => (if handler.second == "b" { vec![b] } else { vec![b, c] }, vec![a]),
            Handled | Override => (
                ForgeHandlers::reads(ip, &handler).into_iter().map(|word| word as usize).collect(),
                match handler.second {
                    "a" => vec![a],
                    "an" => vec![a, (*ip.add(1)).a as usize],
                    "c" if step.c >= 0 => vec![c],
                    _ => vec![],
                },
            ),
            Math => {
                step.function = ForgeLibrary::math_name((*ip).table);
                let uses = match handler.second {
                    "1" => vec![b],
                    "2" => vec![b, c],
                    _ => vec![b, c, d],
                };
                (uses, vec![a])
            }
            StoreElement => (vec![b, c, d], vec![]),
            StoreField | StoreFieldReal | StoreCell | StoreAtWord | StoreAtWordReal | StoreAtCell => (vec![b, d], vec![]),
            StoreStatic | StoreStaticReal => (vec![d], vec![]),
            NewObject | LoadStatic | LoadStaticReal | Landing | AddressOfSlot | AddressOfStatic => (vec![], vec![a]),
            FrameStruct => (vec![], std::iter::once(a).chain(data(c)).collect()),
            FrameStructLocal => (vec![], data(c).collect()),
            Embedded => (vec![b], vec![a]),

            // From nothing (which only a static may hold), what is there stays: so it is read too
            LoadWords => (std::iter::once(b).chain(data(c).filter(|_| a != 0)).collect(), data(c).collect()),
            SaveWords => (std::iter::once(b).chain(data(d)).collect(), vec![]),
            CopyWords => (data(b).collect(), data(a).collect()),
            MoveWords => (vec![b, d], vec![]),
            SwitchDense | SwitchSparse => {
                step.cases = ForgeCompiled::cases(code, ip, handler.kind);
                (vec![b], vec![])
            }
            Call | CallReal | CallDelegate | CallDelegateReal => {
                let site = (*ip).table as *mut ForgeCallSite;
                step.r#virtual = (*site).callee.is_null();
                step.callee = if step.r#virtual { 0 } else { (*(*site).callee).number };
                let words = std::slice::from_raw_parts(ForgeCallSite::arguments(site), (*site).argument_count as usize);
                step.arguments = words.iter().map(|&word| word as usize).collect();
                (step.arguments.clone(), vec![a])
            }
            Other | Jump | Tick | Rethrow | Unreachable | ReturnNothing => (vec![], vec![]),
        };
        step.uses = uses;
        step.writes = writes;
        step
    }

    fn kind(&self) -> HandlerKind {
        self.handler.kind
    }

    // Run by the handler, with no telling what it reads and writes
    fn opaque(&self) -> bool {
        self.kind() == HandlerKind::Other
    }

    // Run by the handler, which may go past the next instruction
    fn skips(&self) -> bool {
        matches!(self.kind(), HandlerKind::Handled | HandlerKind::Override) && self.handler.fit == "skip"
    }

    fn used(&self) -> BTreeSet<usize> {
        self.uses.iter().copied().collect()
    }
}

// A real value as Rust writes it: an f64, and as an f32 too when it is exactly a float
struct RealText {
    wide: String,
    single: Option<String>,
}

impl RealText {
    fn wide(text: impl Into<String>) -> RealText {
        RealText { wide: text.into(), single: None }
    }

    fn single(text: impl Into<String>) -> RealText {
        let text = text.into();
        RealText { wide: format!("({text} as f64)"), single: Some(text) }
    }

    fn constant(bits: u64) -> RealText {
        RealText { wide: real_literal(bits), single: is_single(bits).then(|| single_literal(bits)) }
    }

    // As an f32, rounded when it is not exactly one
    fn narrow(&self) -> String {
        self.single.clone().unwrap_or_else(|| format!("({} as f32)", self.wide))
    }

    fn fitted(self, width: &str) -> RealText {
        if width == "Single32" && self.single.is_none() { RealText::single(self.narrow()) } else { self }
    }

    fn negated(&self) -> RealText {
        match &self.single {
            Some(single) => RealText::single(format!("(-{single})")),
            None => RealText::wide(format!("(-{})", self.wide)),
        }
    }

    fn test(name: &str, a: &RealText, b: &RealText) -> String {
        match (&a.single, &b.single) {
            (Some(a), Some(b)) => test(name, a, b),
            _ => test(name, &a.wide, &b.wide),
        }
    }

    // Of two floats it is done as floats: the bits a double's result rounded to float has
    fn operation(name: &str, width: &str, a: &RealText, b: &RealText) -> RealText {
        match (&a.single, &b.single) {
            (Some(a), Some(b)) if width == "Single32" => RealText::single(operation(name, a, b)),
            _ => RealText::wide(operation(name, &a.wide, &b.wide)).fitted(width),
        }
    }
}

type Words = Vec<u64>;

fn has(set: &Words, word: usize) -> bool {
    set[word >> 6] >> (word & 63) & 1 != 0
}

fn put(set: &mut Words, word: usize) {
    set[word >> 6] |= 1 << (word & 63);
}

fn remove(set: &mut Words, word: usize) {
    set[word >> 6] &= !(1 << (word & 63));
}

fn join(into: &mut Words, from: &Words) -> bool {
    let mut changed = false;
    for (into, from) in into.iter_mut().zip(from) {
        changed |= from & !*into != 0;
        *into |= from;
    }
    changed
}

const FIRST_PARAMETER: usize = ForgeStack::FIRST_PARAMETER as usize;

// A struct copy of more words than this is a call
const LARGEST_WRITTEN: usize = 24 * 8;

/// One function of a script being written as a Rust one.
pub(crate) struct Method {
    steps: Vec<Step>,
    frame: usize,
    parameters: usize,
    locals: std::ops::Range<usize>,

    // The registers of float type
    floats: std::ops::Range<usize>,
    constants_at: usize,
    constants: Vec<u64>,
    cleared: Vec<usize>,

    // By frame word: kept in the frame only (something may hold its address), a reference, kept as a real, a real
    // that only ever holds a float, and a constant that is another address each load
    memory: Vec<bool>,
    reference: Vec<bool>,
    real: Vec<bool>,
    single: Vec<bool>,

    // The references something is live in while a collection can run: written to the frame as they change
    rooted: Vec<bool>,
    owned: Vec<bool>,

    // By instruction: whether it is reached, the words whose local is newer than the frame before it, those read from it on
    reachable: Vec<bool>,
    dirty: Vec<Words>,
    live: Vec<Words>,
    opaque: bool,
    handled: bool,

    // Whether it has a frame of Forge's while it runs: one that keeps nothing there for anyone is given one only to fault
    framed: bool,

    // The instruction it begins at for real, with its checks and its frame: those before it only look whether there is
    // anything to do, and return when there is not
    start: usize,

    // Its own number (ForgeCallee::number) and the name it is written under
    number: u32,
    name: String,
    text: String,
}

/// What a call by name may take for granted of a function.
pub(crate) struct Known {
    pub name: String,
    pub parameters: usize,

    /// Whether it never throws.
    pub quiet: bool,
}

/// What a function may call by name: the functions written beside it, by their numbers.
pub(crate) type Names = HashMap<u32, Known>;

impl Method {
    pub(crate) unsafe fn new(module: &ForgeModule, callee: *mut ForgeCallee, count: usize) -> Method {
        let callee = &*callee;
        let frame = callee.frame_words as usize;
        let constants_at = callee.constants_at as usize;
        let constants = std::slice::from_raw_parts(callee.constants, callee.constant_count as usize).to_vec();
        let references: Vec<usize> =
            std::slice::from_raw_parts(callee.reference_words, callee.reference_count as usize).iter().map(|&word| word as usize).collect();
        let steps: Vec<Step> = (0..count).map(|i| Step::read(callee.code, i)).collect();
        let sets = vec![vec![0u64; frame.div_ceil(64)]; count];
        let opaque = steps.iter().any(Step::opaque);
        let mut method = Method {
            frame,
            parameters: callee.parameters as usize,
            locals: callee.locals_at as usize..(callee.locals_at + callee.locals) as usize,
            floats: callee.floats_at as usize..(callee.floats_at + callee.floats) as usize,
            constants_at,
            cleared: references[callee.cleared_references_from as usize..].to_vec(),
            memory: (0..frame).map(|word| word < FIRST_PARAMETER).collect(),
            reference: vec![false; frame],
            rooted: vec![false; frame],
            real: vec![false; frame],
            single: vec![false; frame],
            owned: vec![false; frame],
            reachable: vec![false; count],
            dirty: sets.clone(),
            live: sets,
            opaque,
            handled: opaque || steps.iter().any(|step| matches!(step.kind(), HandlerKind::Handled | HandlerKind::Override)),
            framed: true,
            start: 0,
            number: callee.number,
            name: String::new(),
            text: String::new(),
            constants,
            steps,
        };
        for word in references {
            method.reference[word] = true;
        }
        for (k, &constant) in method.constants.iter().enumerate() {
            method.owned[constants_at + k] = module.owns(constant);
        }

        method.find_memory();
        method.find_reals();
        method.find_singles();
        method.reach();
        if opaque {
            method.rooted.clone_from(&method.reference);
            method.find_dirty();
            method.find_live();
        } else {
            method.find_live();
            method.find_rooted();
            method.find_dirty();
        }

        method.framed = method.needs_frame();
        method.start = method.find_start();
        method
    }

    /// How many parameters it has.
    pub(crate) fn parameters(&self) -> usize {
        self.parameters
    }

    /// Whether it never throws: it calls nothing, does not loop, and nothing in it has a fault.
    pub(crate) fn is_quiet(&self) -> bool {
        !self.framed && self.reached().all(|step| Self::quiet(step) && !step.handler.ticks)
    }

    fn reached(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().zip(&self.reachable).filter(|(_, &reachable)| reachable).map(|(step, _)| step)
    }

    // Instructions that can neither throw nor need a frame
    fn quiet(step: &Step) -> bool {
        use HandlerKind::*;
        matches!(
            step.kind(),
            Int | IntK | IntLeft | IntRight | AndNeg | AndNot | Real | RealK | RealLeft | RealRight
                | CompareInt | CompareIntK | CompareReal | CompareRealK
                | Copy | CopyReal | Negate | NegateReal | Complement | IntToReal | IntToSingle | RealToInt | ToBool | NotBool
                | LoadStatic | LoadStaticReal
                | BranchInt | BranchIntK | BranchReal | BranchRealK | BranchIf | SwitchDense | SwitchSparse | Jump | Return | ReturnNothing
        )
    }

    // Those that can come before the function's checks too: their fault is raised in a frame made for it
    fn early(step: &Step) -> bool {
        use HandlerKind::*;
        Self::quiet(step)
            || step.not_taken.is_none()
                && matches!(
                    step.kind(),
                    LoadField | LoadFieldReal | LoadCell | ArrayLength | LoadElement | LoadArrayField | LoadArrayFieldReal | LoadArrayCell
                )
    }

    // After the last return before which nothing needs the checks: every way on from there passes the instruction found
    fn find_start(&self) -> usize {
        if self.opaque || self.frame > ForgeStack::SPARE || !(self.framed || self.calls()) {
            return 0;
        }

        let (mut start, mut furthest, mut returned) = (0, 0, false);
        for (i, step) in self.steps.iter().enumerate().filter(|&(i, _)| self.reachable[i]) {
            if returned && furthest <= i {
                start = i;
            }
            if !Self::early(step)
                || step.handler.ticks
                || step.uses.iter().any(|&word| self.memory[word])
                || step.writes.iter().any(|&word| self.memory[word] || self.rooted[word])
            {
                break;
            }
            returned |= matches!(step.kind(), HandlerKind::Return | HandlerKind::ReturnNothing);
            furthest = self.next(i).into_iter().fold(furthest, usize::max);
        }

        // Nothing may come back to before it
        let returns = |i: usize| self.reachable[i] && self.next(i).into_iter().any(|next| next <= i && next < start);
        if (0..self.steps.len()).any(returns) { 0 } else { start }
    }

    // Whether a collection can run inside an instruction, or a catch go on after one
    fn stops(&self, step: &Step) -> bool {
        use HandlerKind::*;
        match step.kind() {
            BranchInt | BranchIntK | BranchReal | BranchRealK | BranchIf | SwitchDense | SwitchSparse => false,
            NewObject | NewArray | Landing | ThrowTo | Rethrow | Handled | Override | Other => true,
            Call | CallReal | CallDelegate | CallDelegateReal => true,
            _ => step.not_taken.is_some(),
        }
    }

    // A reference read again after such an instruction: what one only reads itself is stored for it
    fn find_rooted(&mut self) {
        for i in 0..self.steps.len() {
            if !self.reachable[i] || !self.stops(&self.steps[i]) {
                continue;
            }

            let after = self.after(i);
            for word in 0..self.frame {
                self.rooted[word] |= self.reference[word] && has(&after, word) && !self.steps[i].writes.contains(&word);
            }
        }
    }

    // Whether the collector or a handler may look for something in its frame: it allocates, holds a reference while it
    // calls, catches, or leaves an instruction to its handler
    fn needs_frame(&self) -> bool {
        use HandlerKind::*;
        self.handled
            || self.frame > ForgeStack::SPARE
            || self.memory[FIRST_PARAMETER..].contains(&true)
            || self.rooted.contains(&true)
            || self.steps.iter().zip(&self.reachable).any(|(step, &reachable)| {
                reachable && self.stops(step) && (step.not_taken.is_some() || !matches!(step.kind(), Call | CallReal | CallDelegate | CallDelegateReal))
            })
    }

    fn calls(&self) -> bool {
        self.steps.iter().any(Self::is_call)
    }

    fn is_call(step: &Step) -> bool {
        use HandlerKind::*;
        matches!(step.kind(), Call | CallReal | CallDelegate | CallDelegateReal)
    }

    // Whether a loop's turns (the jump back of it is i) are counted where the script's time is. Host functions leave the
    // clock to be looked at on the next tick, so one that may call them counts each turn there; so does a loop around a
    // call, which costs more than the count, and a local for it would keep a register through the call
    fn counts_in_place(&self, i: usize) -> bool {
        let step = &self.steps[i];
        let start = i.min(step.taken.unwrap_or(i)).min(step.not_taken.unwrap_or(i));
        self.handled || self.steps[start..i].iter().any(Self::is_call)
    }

    // The words something may hold the address of stay in the frame: a local passed by reference, a struct kept there
    // whole. One whose words are only read, written and copied (FrameStructLocal) has no address
    fn find_memory(&mut self) {
        for step in &self.steps {
            let c = step.c as usize;
            match step.kind() {
                HandlerKind::AddressOfSlot => self.memory[c] = true,
                HandlerKind::FrameStruct => self.memory[c..=c + step.b as usize].fill(true),
                _ => {}
            }
        }
    }

    // Which words are kept as reals: those real instructions read and write and integer ones do not
    fn find_reals(&mut self) {
        use HandlerKind::*;
        let mut whole = vec![false; self.frame];
        let real = &mut self.real;
        for s in &self.steps {
            let (a, b, c, d) = (s.a, s.b as usize, s.c as usize, s.d as usize);
            let fitted = s.handler.fit != "Whole";
            match s.kind() {
                Real | RealLeft | RealRight | RealK | CopyReal | NegateReal => {
                    s.uses.iter().for_each(|&word| real[word] = true);
                    real[a] = true;
                }
                CompareReal | CompareRealK | RealToInt => {
                    s.uses.iter().for_each(|&word| real[word] = true);
                    whole[a] = true;
                }
                BranchReal | BranchRealK => s.uses.iter().for_each(|&word| real[word] = true),
                IntToReal | IntToSingle | LoadFieldReal | LoadAtReal => {
                    whole[b] = true;
                    real[a] = true;
                }
                LoadArrayFieldReal | LoadArrayInsideReal => {
                    whole[b] = true;
                    whole[c] = true;
                    real[a] = true;
                }
                LoadStaticReal | CallReal | CallDelegateReal => real[a] = true,
                StoreFieldReal | StoreAtWordReal => {
                    whole[b] = true;
                    real[d] = true;
                }
                StoreStaticReal => real[d] = true,
                LoadElement => {
                    whole[b] = true;
                    whole[c] = true;
                    if s.handler.first == "SingleElement" {
                        real[a] = true;
                    } else if s.handler.first != "LongElement" || fitted {
                        whole[a] = true;
                    }
                }
                StoreElement => {
                    whole[b] = true;
                    whole[c] = true;
                    if s.handler.first == "SingleElement" {
                        real[d] = true;
                    } else if s.handler.first != "LongElement" {
                        whole[d] = true;
                    }
                }
                LoadCell | LoadArrayCell | LoadArrayInside | LoadAtCell if s.handler.first != "LongElement" => {
                    s.uses.iter().for_each(|&word| whole[word] = true);
                    if s.handler.first == "SingleElement" { real[a] = true } else { whole[a] = true }
                }
                StoreCell | StoreAtCell => {
                    whole[b] = true;
                    if s.handler.first == "SingleElement" { real[d] = true } else { whole[d] = true }
                }
                LoadField | LoadArrayField | LoadArrayInside | LoadAt => {
                    s.uses.iter().for_each(|&word| whole[word] = true);
                    whole[a] |= fitted;
                }
                StoreField | StoreAtWord => {
                    whole[b] = true;
                    whole[d] |= fitted;
                }
                Copy if !fitted => {}
                Call | CallDelegate | Return | LoadStatic | StoreStatic | Handled | Override | Other | FrameStructLocal | CopyWords => {}
                FrameStruct => whole[a] = true,
                LoadWords | SaveWords => {
                    whole[b] = true;
                    let at = if s.kind() == LoadWords { c } else { d };
                    for (word, &place) in s.data.clone().zip(&s.places) {
                        match ForgeCells::cell_of(place) {
                            ForgeCell::Word => {}
                            ForgeCell::Single => real[at + word] = true,
                            _ => whole[at + word] = true,
                        }
                    }
                }
                Math if matches!(s.handler.first, "f64" | "f32") => {
                    s.uses.iter().for_each(|&word| real[word] = true);
                    real[a] = true;
                }
                _ => {
                    s.uses.iter().for_each(|&word| whole[word] = true);
                    if !s.writes.is_empty() {
                        whole[a] = true;
                    }
                }
            }
        }

        for word in 0..self.frame {
            real[word] &= !whole[word] && !self.reference[word];
        }

        // A word only ever copied is kept as what it is copied to or from
        let constants = self.constants_at..self.constants_at + self.constants.len();
        let reference = &self.reference;
        let mut alike = |a: usize, b: usize| {
            let other = if real[a] { b } else { a };
            let changes = real[a] != real[b] && !whole[other] && !reference[other];
            real[other] |= changes;
            changes
        };
        let mut changed = true;
        while changed {
            changed = false;
            for s in &self.steps {
                let b = s.b as usize;
                if s.kind() == Copy && s.handler.fit == "Whole" && !constants.contains(&b) {
                    changed |= alike(s.a, b);
                } else if s.kind() == CopyWords {
                    for word in s.data.clone() {
                        changed |= alike(s.a + word, b + word);
                    }
                }
            }
        }
    }

    // Which reals are kept as floats: the registers of float type, and those every write gives one exactly. What an
    // instruction nothing is known of writes may be any
    fn find_singles(&mut self) {
        let given = FIRST_PARAMETER + self.parameters;
        self.single = (0..self.frame).map(|word| !self.opaque && word >= given && self.kept_real(word)).collect();
        let mut changed = true;
        while changed {
            changed = false;
            for s in &self.steps {
                for &word in &s.writes {
                    if self.single[word] && !self.floats.contains(&word) && !self.writes_single(s, word) {
                        self.single[word] = false;
                        changed = true;
                    }
                }
            }
        }
    }

    // Whether what an instruction writes to a word kept as a real is exactly a float
    fn writes_single(&self, s: &Step, word: usize) -> bool {
        use HandlerKind::*;
        match s.kind() {
            Real | RealK | RealLeft | RealRight | IntToReal | LoadFieldReal | LoadAtReal | LoadStaticReal | LoadArrayFieldReal
            | LoadArrayInsideReal | CallReal | CallDelegateReal => s.handler.fit == "Single32",
            CopyReal | NegateReal => s.handler.fit == "Single32" || self.holds_single(s.b as usize),
            Copy => s.handler.fit == "Whole" && self.holds_single(s.b as usize),
            CopyWords => self.holds_single(s.b as usize + word - s.a),
            LoadWords => ForgeCells::cell_of(s.places[word - s.c as usize - 1]) == ForgeCell::Single,
            LoadElement | LoadCell | LoadArrayCell | LoadArrayInside | LoadAtCell => s.handler.first == "SingleElement",
            Math => s.handler.first == "f32",
            IntToSingle | FrameStruct | FrameStructLocal => true,
            _ => false,
        }
    }

    fn holds_single(&self, word: usize) -> bool {
        if self.is_constant(word) { !self.owned[word] && is_single(self.constant(word)) } else { self.single[word] }
    }

    fn is_constant(&self, word: usize) -> bool {
        word >= self.constants_at && word < self.constants_at + self.constants.len()
    }

    // What nobody reads is written to
    fn is_discard(&self, word: usize) -> bool {
        word == self.frame - 1
    }

    // Kept in a Rust local (a constant is written where it is read)
    fn is_local(&self, word: usize) -> bool {
        !self.memory[word] && !self.is_constant(word) && !self.is_discard(word)
    }

    fn next(&self, i: usize) -> Vec<usize> {
        use HandlerKind::*;
        let s = &self.steps[i];
        let after = (i + 1 < self.steps.len()).then_some(i + 1);
        match s.kind() {
            Return | ReturnNothing | ThrowOut | Rethrow => vec![],
            Jump | ThrowTo => s.taken.into_iter().collect(),
            Unreachable => s.not_taken.into_iter().collect(),
            SwitchDense | SwitchSparse => s.cases.iter().map(|&(_, target)| target).chain(s.not_taken).collect(),
            BranchInt | BranchIntK | BranchReal | BranchRealK | BranchIf => s.taken.into_iter().chain(s.not_taken).collect(),

            // Not where it says it goes on to when there is a catch: its handler goes to the next instruction
            Handled | Override => {
                let past = (s.skips() && i + 2 < self.steps.len()).then_some(i + 2);
                after.into_iter().chain(past).chain(s.not_taken).collect()
            }
            _ => {
                let falls = if s.taken.is_none() || s.opaque() { after } else { None };
                s.taken.into_iter().chain(s.not_taken).chain(falls).collect()
            }
        }
    }

    fn reach(&mut self) {
        let mut waiting = vec![0];
        while let Some(i) = waiting.pop() {
            if !self.reachable[i] {
                self.reachable[i] = true;
                waiting.extend(self.next(i));
            }
        }
    }

    // Forward: which words' locals the frame does not have yet. A rooted reference is written
    // to both (every one is, beside an instruction nothing is known of)
    fn find_dirty(&mut self) {
        for word in (FIRST_PARAMETER..FIRST_PARAMETER + self.parameters).chain(self.locals.clone()) {
            if self.is_local(word) && !self.reference[word] {
                put(&mut self.dirty[0], word);
            }
        }

        let mut changed = true;
        while changed {
            changed = false;
            for i in 0..self.steps.len() {
                if !self.reachable[i] {
                    continue;
                }
                let step = &self.steps[i];
                let mut after = vec![0; self.dirty[i].len()];
                if !step.opaque() {
                    after.clone_from(&self.dirty[i]);
                    if step.kind() == HandlerKind::Handled {
                        step.uses.iter().for_each(|&word| remove(&mut after, word));
                    } else {
                        for &word in &step.writes {
                            if self.is_local(word) && !self.rooted[word] {
                                put(&mut after, word);
                            }
                        }
                    }
                }

                for next in self.next(i) {
                    changed |= join(&mut self.dirty[next], &after);
                }
            }
        }
    }

    // Backward: which locals are read before they are written again (stored to the frame counts as read). `live[i]` is
    // what is live before instruction i
    fn find_live(&mut self) {
        let mut changed = true;
        while changed {
            changed = false;
            for i in (0..self.steps.len()).rev() {
                if !self.reachable[i] {
                    continue;
                }
                let step = &self.steps[i];
                let before = if step.opaque() {
                    self.dirty[i].clone()
                } else {
                    let mut before = self.after(i);
                    step.writes.iter().for_each(|&word| remove(&mut before, word));
                    for &word in &step.uses {
                        if self.is_local(word) {
                            put(&mut before, word);
                        }
                    }

                    // A catch is reached with what was there before the instruction wrote anything
                    if let Some(caught) = step.not_taken {
                        join(&mut before, &self.live[caught]);
                    }
                    before
                };
                changed |= join(&mut self.live[i], &before);
            }
        }
    }

    fn after(&self, i: usize) -> Words {
        let mut after = vec![0; self.live[i].len()];
        for next in self.next(i) {
            join(&mut after, &self.live[next]);
        }
        after
    }

    /// Writes the function as `d<name>`, and its entry from a frame as `f<name>`.
    pub(crate) fn write(mut self, to: &mut String, name: &str, names: &Names) {
        let count = self.steps.len();
        self.name = name.to_string();
        let mut texts: Vec<(usize, String, bool)> = Vec::new();
        for i in (0..count).filter(|&i| self.reachable[i]).collect::<Vec<_>>() {
            if i > 0 && i == self.start {
                self.begin();
            }
            let falls = self.step(i, names);
            texts.push((i, std::mem::take(&mut self.text), falls));
        }

        // A block starts where something jumps to, and after an instruction that does not go on
        let mut starts = BTreeSet::from([0]);
        for (_, text, _) in &texts {
            starts.extend(Flow::targets(text).map(|(at, _)| at));
        }
        let mut blocks: Vec<Block> = Vec::new();
        let mut falls = false;
        for (i, text, goes_on) in texts {
            if !falls || starts.contains(&i) {
                if falls {
                    let last = blocks.last_mut().expect("a block before");
                    let _ = writeln!(last.text, "{END}{i}{END}");
                }
                blocks.push(Block { at: i, text: String::new() });
            }
            let block = blocks.last_mut().expect("a block");
            block.text.push_str(&text);
            falls = goes_on;
            if falls && i + 1 == count {
                block.text.push_str("return 0;\n");
            }
        }

        let (body, dispatched) = Flow::write(blocks);
        let words: Vec<usize> = (FIRST_PARAMETER..FIRST_PARAMETER + self.parameters).collect();
        let given: String = words.iter().map(|word| format!(", *f.add({word}) as i64")).collect();
        let taken: String = words.iter().map(|word| format!(", a{word}: i64")).collect();
        let _ = writeln!(
            to,
            "unsafe fn f{name}(c: *mut ForgeInstruction, f: *mut u64) {{\n\
             let x = *f.add({}) as *mut ForgeContext;\n\
             ForgeCompiled::left(x, f, d{name}(x, *f.add({}) as *mut ForgeCallee, f{given}));\n}}\n\
             unsafe fn d{name}(x: *mut ForgeContext, t: *mut ForgeCallee, f: *mut u64{taken}) -> i64 {{",
            ForgeStack::CONTEXT_WORD,
            ForgeStack::CALLEE_WORD
        );
        if self.start == 0 {
            self.begin();
        }
        self.line("let c = ForgeCompiled::code(t);");
        self.declare();
        if dispatched {
            self.line("let mut at = 0usize;");
        }
        to.push_str(&self.text);
        to.push_str(&body);
        to.push_str("}\n\n");
    }

    // Whether there is room for it, a call counted against the script's time, and its frame
    fn begin(&mut self) {
        if self.framed {
            self.line(&format!("if !ForgeCompiled::enter(x, t, f, {}) {{ return 0; }}", self.frame));
        } else if self.calls() {
            self.line("if !ForgeCompiled::begin(x, t, f) { return 0; }");
        }
        let constants = if self.opaque { self.constants.len() } else { 0 };
        for word in self.constants_at..self.constants_at + constants {
            self.line(&format!("*f.add({word}) = {};", self.raw(word)));
        }

        // The frame's words its code does not keep as locals, and the references the collector finds there
        if self.framed {
            for word in FIRST_PARAMETER..FIRST_PARAMETER + self.parameters {
                if self.memory[word] || self.reference[word] {
                    self.line(&format!("*f.add({word}) = a{word} as u64;"));
                }
            }
        }
        let mut zeroed: BTreeSet<usize> = if self.framed { self.cleared.iter().copied().collect() } else { BTreeSet::new() };
        zeroed.extend(self.locals.clone().filter(|&word| self.memory[word]));
        for word in zeroed {
            self.line(&format!("*f.add({word}) = 0;"));
        }
    }

    fn declare(&mut self) {
        let mut used = BTreeSet::new();
        for step in self.reached() {
            used.extend(step.uses.iter().chain(&step.writes).copied());
        }
        for word in FIRST_PARAMETER..self.constants_at {
            if self.is_local(word) && (used.contains(&word) || has(&self.live[0], word) || self.dirty.iter().any(|set| has(set, word))) {
                let real = self.real[word];
                let start = match word < FIRST_PARAMETER + self.parameters {
                    true if real => format!("f64::from_bits(a{word} as u64)"),
                    true => format!("a{word}"),
                    false => if real { "0.0" } else { "0" }.to_string(),
                };
                let kind = match real {
                    true if self.single[word] => "f32",
                    true => "f64",
                    false => "i64",
                };
                self.line(&format!("let mut w{word}: {kind} = {start};"));
            }
        }

        if (0..self.steps.len()).any(|i| self.steps[i].handler.ticks && !self.counts_in_place(i)) {
            self.line("let mut turns = 0i32;");
        }
    }

    fn loaded(&self, word: usize) -> String {
        if self.real[word] {
            self.kept(word, &RealText::wide(format!("f64::from_bits(*f.add({word}))")))
        } else {
            format!("(*f.add({word}) as i64)")
        }
    }

    // A value as the local of a real keeps it
    fn kept(&self, word: usize, value: &RealText) -> String {
        if self.single[word] { value.narrow() } else { value.wide.clone() }
    }

    fn constant(&self, word: usize) -> u64 {
        self.constants[word - self.constants_at]
    }

    // A word read as an integer (or a reference), as a real, and as the bits the frame holds

    fn int(&self, word: usize) -> String {
        if self.is_constant(word) {
            return if self.owned[word] { self.owned_constant(word) } else { literal(self.constant(word) as i64) };
        }
        match (self.is_local(word), self.real[word]) {
            (false, _) => format!("(*f.add({word}) as i64)"),
            (true, true) => format!("({}.to_bits() as i64)", self.real_of(word).wide),
            _ => format!("w{word}"),
        }
    }

    fn real_of(&self, word: usize) -> RealText {
        if self.is_constant(word) && !self.owned[word] {
            return RealText::constant(self.constant(word));
        }
        match (self.is_local(word), self.real[word]) {
            (true, true) if self.single[word] => RealText::single(format!("w{word}")),
            (true, true) => RealText::wide(format!("w{word}")),
            (false, _) if !self.is_constant(word) => RealText::wide(format!("f64::from_bits(*f.add({word}))")),
            _ => RealText::wide(format!("f64::from_bits({} as u64)", self.int(word))),
        }
    }

    // A constant the script's module made (a text): read where it is used, a local would keep a register through every call
    fn owned_constant(&self, word: usize) -> String {
        format!("(*ForgeCompiled::constants(t).add({}) as i64)", word - self.constants_at)
    }

    fn raw(&self, word: usize) -> String {
        format!("({} as u64)", self.int(word))
    }

    fn line(&mut self, line: &str) {
        self.text.push_str(line);
        self.text.push('\n');
    }

    fn set_int(&mut self, word: usize, value: &str) {
        let line = if self.is_discard(word) {
            format!("let _ = {value};")
        } else if !self.is_local(word) {
            format!("*f.add({word}) = {value} as u64;")
        } else if self.rooted[word] && self.framed {
            format!("w{word} = {value}; *f.add({word}) = w{word} as u64;")
        } else if self.real[word] {
            format!("w{word} = {};", self.kept(word, &RealText::wide(format!("f64::from_bits({value} as u64)"))))
        } else {
            format!("w{word} = {value};")
        };
        self.line(&line);
    }

    fn set_real(&mut self, word: usize, value: &RealText) {
        if self.is_discard(word) {
            self.line(&format!("let _ = {};", value.wide));
        } else if self.kept_real(word) {
            self.line(&format!("w{word} = {};", self.kept(word, value)));
        } else {
            self.set_int(word, &format!("({}.to_bits() as i64)", value.wide));
        }
    }

    fn kept_real(&self, word: usize) -> bool {
        self.is_local(word) && self.real[word]
    }

    // Goes on at `target`, the last thing the instruction does
    fn end(&mut self, i: usize, target: usize) -> bool {
        if target != i + 1 {
            self.line(&format!("{END}{target}{END}"));
        }
        target == i + 1
    }

    fn branch(&mut self, i: usize, test: &str) -> bool {
        let s = &self.steps[i];
        let (taken, not_taken) = (s.taken.expect("a branch's target"), s.not_taken.expect("a branch's other target"));
        if taken == i + 1 && not_taken != i + 1 {
            self.line(&format!("if !({test}) {{ {} }}", go(not_taken)));
            return true;
        }
        self.line(&format!("if {test} {{ {} }}", go(taken)));
        self.end(i, not_taken)
    }

    // Where a fault goes: the catch of the instruction, or out of the function
    fn out(s: &Step) -> String {
        s.not_taken.map_or("return ForgeCompiled::out(x, f);".to_string(), go)
    }

    // The frame the handler of an instruction runs in, when the function has none (yet)
    fn frame(&self, i: usize) -> &'static str {
        if self.framed && i >= self.start { "" } else { "ForgeCompiled::frame(x, t, f); " }
    }

    // The words an instruction reads, stored for its handler
    fn stored(&self, words: impl IntoIterator<Item = usize>) -> String {
        words
            .into_iter()
            .filter(|&word| !self.is_discard(word) && (self.is_constant(word) || self.is_local(word)))
            .map(|word| format!("*f.add({word}) = {}; ", self.raw(word)))
            .collect()
    }

    // The instruction left to its handler, which raises its fault; its operands stored for it
    fn fault(&self, i: usize) -> String {
        let s = &self.steps[i];
        let used = if s.kind() == HandlerKind::SaveWords { BTreeSet::from([s.b as usize]) } else { s.used() };
        format!("{{ {}{}ForgeCompiled::fault(c, {}, {i}, f); {} }}", self.frame(i), self.stored(used), self.steps.len(), Self::out(s))
    }

    // Begins a block with the struct an instruction copies into, as `o`
    fn begin_struct(&mut self, i: usize, s: &Step) {
        let fault = self.fault(i);
        self.line(&format!("{{ let o = {} as *mut u64; if o.is_null() {fault}", self.int(s.b as usize)));
    }

    // Of the words an instruction writes of a struct kept at `at`, those read after it: a struct is copied whole, and
    // often little of it is used
    fn read_after(&self, i: usize, data: &Range<usize>, at: usize) -> Vec<usize> {
        let after = self.after(i);
        data.clone().filter(|&word| !self.is_local(at + word) || has(&after, at + word)).collect()
    }

    // Writes one instruction; whether it goes on to the one after it
    fn step(&mut self, i: usize, names: &Names) -> bool {
        use HandlerKind::*;
        let s = self.steps[i].clone();
        let count = self.steps.len();
        if s.handler.ticks {
            self.line(if self.counts_in_place(i) {
                "ForgeCompiled::tick(x, t);"
            } else {
                "turns += 1; if turns == 1024 { turns = 0; ForgeCompiled::charge(x, t, 1024); }"
            });
        }

        let (a, b, c, d) = (s.a, s.b as usize, s.c as usize, s.d as usize);
        let Handler { first, second, fit: width, .. } = s.handler;
        match s.kind() {
            Int => self.set_int(a, &fit(width, &operation(first, &self.int(b), &self.int(c)))),
            IntK => self.set_int(a, &fit(width, &operation(first, &self.int(b), &literal(s.d as i64)))),
            IntChecked => {
                self.line(&format!("if {} == 0 {}", self.int(c), self.fault(i)));
                self.set_int(a, &fit(width, &operation(first, &self.int(b), &self.int(c))));
            }
            Real => self.set_real(a, &RealText::operation(first, width, &self.real_of(b), &self.real_of(c))),
            RealK => self.set_real(a, &RealText::operation(first, width, &self.real_of(b), &RealText::constant(s.bits))),
            RealLeft | RealRight => {
                let inner = RealText::operation(first, width, &self.real_of(b), &self.real_of(c));
                let other = self.real_of(d);
                let (left, right) = if s.kind() == RealLeft { (&inner, &other) } else { (&other, &inner) };
                self.set_real(a, &RealText::operation(second, width, left, right));
            }
            IntLeft | IntRight => {
                let inner = operation(first, &self.int(b), &self.int(c));
                let other = self.int(d);
                let whole = if s.kind() == IntLeft { operation(second, &inner, &other) } else { operation(second, &other, &inner) };
                self.set_int(a, &fit(width, &whole));
            }
            AndNeg => self.set_int(a, &fit(width, &format!("({} & {})", self.int(c), fit(width, &format!("{}.wrapping_neg()", self.int(b)))))),
            AndNot => self.set_int(a, &fit(width, &format!("({} & {})", self.int(c), fit(width, &format!("(!{})", self.int(b)))))),
            CompareInt => self.set_int(a, &flag(&test(first, &self.int(b), &self.int(c)))),
            CompareIntK => self.set_int(a, &flag(&test(first, &self.int(b), &literal(s.d as i64)))),
            CompareReal => self.set_int(a, &flag(&RealText::test(first, &self.real_of(b), &self.real_of(c)))),
            CompareRealK => self.set_int(a, &flag(&RealText::test(first, &self.real_of(b), &RealText::constant(s.bits)))),
            BranchInt => return self.branch(i, &test(first, &self.int(b), &self.int(c))),
            BranchIntK => return self.branch(i, &test(first, &self.int(b), &literal(s.d as i64))),
            BranchReal => return self.branch(i, &RealText::test(first, &self.real_of(b), &self.real_of(c))),
            BranchRealK => return self.branch(i, &RealText::test(first, &self.real_of(b), &RealText::constant(s.bits))),
            BranchIf => return self.branch(i, &format!("{} != 0", self.int(a))),
            Jump => return self.end(i, s.taken.expect("a jump's target")),
            Tick => {}
            Copy if width == "Whole" && self.kept_real(a) => self.set_real(a, &self.real_of(b)),
            Copy => self.set_int(a, &fit(width, &self.int(b))),
            CopyReal => self.set_real(a, &self.real_of(b).fitted(width)),
            Negate => self.set_int(a, &fit(width, &format!("{}.wrapping_neg()", self.int(b)))),
            NegateReal => self.set_real(a, &self.real_of(b).negated().fitted(width)),
            IntToReal => self.set_real(a, &RealText::wide(format!("({} as f64)", self.int(b))).fitted(width)),
            IntToSingle => self.set_real(a, &RealText::single(format!("({} as f32)", self.int(b)))),
            RealToInt => self.set_int(a, &fit(width, &format!("ForgeCompiled::real_to_int({})", self.real_of(b).wide))),
            ToBool => self.set_int(a, &flag(&format!("{} != 0", self.int(b)))),
            NotBool => self.set_int(a, &flag(&format!("{} == 0", self.int(b)))),
            Complement => self.set_int(a, &fit(width, &format!("(!{})", self.int(b)))),

            NewArray => {
                self.line(&format!("if ({} as u64) > i32::MAX as u64 {}", self.int(b), self.fault(i)));
                let size = match first {
                    "ByteElement" => 1,
                    "IntElement" | "SingleElement" => 4,
                    _ => 8,
                };
                self.set_int(a, &format!("ForgeCompiled::allocate_array(f, {}, {size}, (*c.add({i})).d)", self.int(b)));
            }
            LoadElement => {
                self.element(i, b, c);
                if first == "SingleElement" {
                    self.set_real(a, &RealText::single("*(a.add(2) as *mut f32).add(at)"));
                } else if first == "LongElement" && width == "Whole" && self.kept_real(a) {
                    self.set_real(a, &RealText::wide("*(a.add(2) as *mut f64).add(at)"));
                } else {
                    self.set_int(a, &fit(width, &format!("(*(a.add(2) as *mut {}).add(at) as i64)", element_type(first))));
                }
                self.line("}");
            }
            StoreElement => {
                self.element(i, b, c);
                let line = if first == "SingleElement" {
                    format!("*(a.add(2) as *mut f32).add(at) = {};", self.real_of(d).narrow())
                } else if first == "LongElement" && self.kept_real(d) {
                    format!("*(a.add(2) as *mut f64).add(at) = {};", self.real_of(d).wide)
                } else {
                    let kind = element_type(first);
                    format!("*(a.add(2) as *mut {kind}).add(at) = {} as {kind};", self.int(d))
                };
                self.line(&line);
                self.line("}");
            }
            ArrayLength => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                self.set_int(a, &fit(width, &format!("(*({} as *mut i64).add(1))", self.int(b))));
            }
            LoadArrayField | LoadArrayFieldReal => {
                self.line(&format!("{{ let a = {} as *mut u64; let at = {};", self.int(b), self.int(c)));
                self.line("let o = if a.is_null() || (at as u64) >= *a.add(1) { std::ptr::null_mut() } else { *a.add(2).add(at as usize) as *mut u64 };");
                self.line(&format!("if o.is_null() {}", self.fault(i)));
                self.load_word(&s, &format!("*o.add({d})"), s.kind() == LoadArrayFieldReal);
                self.line("}");
            }
            LoadArrayCell => {
                self.line(&format!("{{ let a = {} as *mut u64; let at = {};", self.int(b), self.int(c)));
                self.line("let o = if a.is_null() || (at as u64) >= *a.add(1) { std::ptr::null_mut() } else { *a.add(2).add(at as usize) as *mut u8 };");
                self.line(&format!("if o.is_null() {}", self.fault(i)));
                self.load_cell(&s, &format!("o.add({d})"));
                self.line("}");
            }
            LoadArrayInside | LoadArrayInsideReal => {
                self.element(i, b, c);
                let inside = format!("(a as *mut u8).add(at * {} + {})", s.bits, 8 + d);
                if s.kind() == LoadArrayInsideReal || first == "LongElement" {
                    self.load_word(&s, &format!("*({inside} as *mut u64)"), s.kind() == LoadArrayInsideReal);
                } else {
                    self.load_cell(&s, &inside);
                }
                self.line("}");
            }
            ElementStruct => {
                self.element(i, b, c);
                self.set_int(a, &format!("((a as *mut u8).add(at * {d} + 8) as i64)"));
                self.line("}");
            }

            LoadField | LoadFieldReal => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                self.load_word(&s, &format!("*({} as *mut u64).add({c})", self.int(b)), s.kind() == LoadFieldReal);
            }
            StoreField | StoreFieldReal => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                self.store_word(&s, &format!("*({} as *mut u64).add({c})", self.int(b)), s.kind() == StoreFieldReal);
            }
            LoadCell => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                self.load_cell(&s, &format!("({} as *mut u8).add({c})", self.int(b)));
            }
            StoreCell => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                let (kind, value) = if first == "SingleElement" { ("f32", self.real_of(d).narrow()) } else { (element_type(first), format!("{} as {}", self.int(d), element_type(first))) };
                self.line(&format!("*(({} as *mut u8).add({c}) as *mut {kind}) = {value};", self.int(b)));
            }
            LoadStatic | LoadStaticReal => self.load_word(&s, &format!("*((*c.add({i})).table as *mut u64)"), s.kind() == LoadStaticReal),
            StoreStatic | StoreStaticReal => self.store_word(&s, &format!("*((*c.add({i})).table as *mut u64)"), s.kind() == StoreStaticReal),
            LoadAt | LoadAtReal => self.load_word(&s, &format!("*({} as *mut u64)", self.int(b)), s.kind() == LoadAtReal),
            StoreAtWord | StoreAtWordReal => self.store_word(&s, &format!("*({} as *mut u64)", self.int(b)), s.kind() == StoreAtWordReal),
            LoadAtCell => match first {
                "SingleElement" => self.set_real(a, &RealText::single(format!("ForgeCompiled::single_at({})", self.int(b)))),
                "ByteElement" => self.set_int(a, &fit(width, &format!("ForgeCompiled::byte_at({})", self.int(b)))),
                _ => self.set_int(a, &fit(width, &format!("ForgeCompiled::int_at({})", self.int(b)))),
            },
            StoreAtCell => {
                let (put, value) = match first {
                    "SingleElement" => ("put_single_at", self.real_of(d).narrow()),
                    "ByteElement" => ("put_byte_at", self.int(d)),
                    _ => ("put_int_at", self.int(d)),
                };
                self.line(&format!("ForgeCompiled::{put}({}, {value});", self.int(b)));
            }
            AddressOfSlot => self.set_int(a, &format!("(f.add({c}) as i64)")),
            AddressOfStatic => self.set_int(a, &format!("((*c.add({i})).table as i64)")),
            NewObject => self.set_int(a, &format!("ForgeCompiled::allocate(f, {c}, (*c.add({i})).d)")),
            FrameStruct | FrameStructLocal => {
                for word in self.read_after(i, &s.data, c) {
                    if self.kept_real(c + word) {
                        self.set_real(c + word, &RealText::constant(0));
                    } else {
                        self.set_int(c + word, "0i64");
                    }
                }
                if s.kind() == FrameStruct {
                    self.set_int(a, &format!("(f.add({c}) as i64)"));
                }
            }
            Embedded => {
                self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                self.set_int(a, &format!("({} as *mut u8).add({c}) as i64", self.int(b)));
            }
            LoadWords => {
                // From nothing, which only a static may hold, nothing
                if a == 0 {
                    self.line(&format!("if {} == 0 {}", self.int(b), self.fault(i)));
                }
                self.line(&format!("{{ let n = {} as *mut u64;", self.int(b)));
                if a != 0 {
                    self.line("if !n.is_null() {");
                }
                for word in self.read_after(i, &s.data, c) {
                    self.load_place(c + word, s.places[word - 1]);
                }
                self.line(if a != 0 { "} }" } else { "}" });
            }
            SaveWords => {
                self.begin_struct(i, &s);
                for (word, &place) in s.data.clone().zip(&s.places) {
                    self.store_place(d + word, place);
                }
                self.line("}");
            }
            CopyWords => {
                for word in self.read_after(i, &s.data, a) {
                    if self.kept_real(a + word) {
                        self.set_real(a + word, &self.real_of(b + word));
                    } else {
                        self.set_int(a + word, &self.int(b + word));
                    }
                }
            }
            MoveWords => {
                self.line(&format!("if {} != 0 {{", self.int(d)));
                self.begin_struct(i, &s);
                if c > LARGEST_WRITTEN {
                    self.line(&format!("ForgeCompiled::move_bytes(o as i64, {}, {c});", self.int(d)));
                } else {
                    // All of them as one
                    let all = if c % 8 == 0 { format!("[u64; {}]", c / 8) } else if c % 4 == 0 { format!("[u32; {}]", c / 4) } else { format!("[u8; {c}]") };
                    let from = format!("({} as *mut u64).add(1) as *mut {all}", self.int(d));
                    self.line(&format!("(o.add(1) as *mut {all}).write_unaligned(({from}).read_unaligned());"));
                }
                self.line("} }");
            }

            SwitchDense | SwitchSparse => {
                self.line(&format!("match {} {{", self.int(b)));
                let mut seen = BTreeSet::new();
                for &(_, target) in &s.cases {
                    if seen.insert(target) {
                        let values: Vec<String> = s.cases.iter().filter(|case| case.1 == target).map(|case| literal(case.0)).collect();
                        self.line(&format!("{} => {{ {} }}", values.join(" | "), go(target)));
                    }
                }
                self.line(&format!("_ => {{ {} }}\n}}", go(s.not_taken.expect("a switch's default"))));
                return false;
            }

            Call | CallReal | CallDelegate | CallDelegateReal => return self.call(i, &s, names),
            Landing => self.set_int(a, &format!("(*f.add({}) as i64)", ForgeStack::EXCEPTION_WORD)),
            ThrowOut | Rethrow | ThrowTo => {
                let line = format!("{}{}ForgeCompiled::fault(c, {count}, {i}, f);", self.frame(i), self.stored(s.used()));
                self.line(&line);
                self.line(&if s.kind() == ThrowTo { go(s.taken.expect("a catch")) } else { "return ForgeCompiled::out(x, f);".to_string() });
                return false;
            }
            Unreachable => {
                self.line(&format!("{}ForgeCompiled::fault(c, {count}, {i}, f); {}", self.frame(i), Self::out(&s)));
                return false;
            }
            Return => {
                self.line(&format!("return {};", self.int(a)));
                return false;
            }
            ReturnNothing => {
                self.line("return 0;");
                return false;
            }
            Handled => self.handled(i, &s),
            Override => {
                // Its operands are put in the frame only on the way to the handler
                self.line(&format!("if ForgeCompiled::overrides(c.add({i}), {}) {{", self.int(s.uses[0])));
                self.handled(i, &s);
                self.line("}");
            }
            Plain => {
                let given: Vec<String> = s.uses.iter().map(|&word| self.int(word)).collect();
                self.set_int(a, &format!("ForgeCompiled::{first}({})", given.join(", ")));
            }
            Math => {
                let words: Vec<String> = s
                    .uses
                    .iter()
                    .map(|&word| match first {
                        "f32" => self.real_of(word).narrow(),
                        "f64" => self.real_of(word).wide,
                        _ => format!("({} as {first})", self.int(word)),
                    })
                    .collect();
                let value = if s.function.is_empty() {
                    let types = vec![first; words.len()].join(", ");
                    format!("std::mem::transmute::<*mut i64, fn({types}) -> {first}>((*c.add({i})).table)({})", words.join(", "))
                } else {
                    format!("{}.{}()", words[0], s.function)
                };
                match first {
                    "f32" => self.set_real(a, &RealText::single(value)),
                    "f64" => self.set_real(a, &RealText::wide(value)),
                    _ => self.set_int(a, &format!("({value} as i64)")),
                }
            }
            Other => {
                self.opaque(i);
                return i + 1 < count;
            }
        }

        true
    }

    // An array and a place in it known to be one, open for what is done there
    fn element(&mut self, i: usize, array: usize, at: usize) {
        self.line(&format!("{{ let a = {} as *mut u64; let at = {};", self.int(array), self.int(at)));
        self.line(&format!("if a.is_null() || (at as u64) >= *a.add(1) {}", self.fault(i)));
        self.line("let at = at as usize;");
    }

    fn load_word(&mut self, s: &Step, from: &str, real: bool) {
        if real || (s.handler.fit == "Whole" && self.kept_real(s.a)) {
            self.set_real(s.a, &RealText::wide(format!("f64::from_bits({from})")).fitted(s.handler.fit));
        } else {
            self.set_int(s.a, &fit(s.handler.fit, &format!("({from} as i64)")));
        }
    }

    // A value that takes less than a word
    fn load_cell(&mut self, s: &Step, at: &str) {
        if s.handler.first == "SingleElement" {
            self.set_real(s.a, &RealText::single(format!("*({at} as *mut f32)")));
        } else {
            self.set_int(s.a, &fit(s.handler.fit, &format!("(*({at} as *mut {}) as i64)", element_type(s.handler.first))));
        }
    }

    // A value of the struct `n` read into a word of the frame
    fn load_place(&mut self, word: usize, place: i32) {
        let at = format!("(n as *mut u8).add({})", ForgeCells::offset_of(place));
        match ForgeCells::cell_of(place) {
            ForgeCell::Single => self.set_real(word, &RealText::single(format!("*({at} as *mut f32)"))),
            ForgeCell::Int => self.set_int(word, &format!("(*({at} as *mut i32) as i64)")),
            ForgeCell::Byte => self.set_int(word, &format!("(*{at} as i64)")),
            ForgeCell::Word if self.kept_real(word) => self.set_real(word, &RealText::wide(format!("*({at} as *mut f64)"))),
            ForgeCell::Word => self.set_int(word, &format!("*({at} as *mut i64)")),
        }
    }

    // A word of the frame written into the struct `o`
    fn store_place(&mut self, word: usize, place: i32) {
        let at = format!("(o as *mut u8).add({})", ForgeCells::offset_of(place));
        let line = match ForgeCells::cell_of(place) {
            ForgeCell::Single => format!("*({at} as *mut f32) = {};", self.real_of(word).narrow()),
            ForgeCell::Int => format!("*({at} as *mut i32) = {} as i32;", self.int(word)),
            ForgeCell::Byte => format!("*{at} = {} as u8;", self.int(word)),
            ForgeCell::Word => format!("*({at} as *mut u64) = {};", self.raw(word)),
        };
        self.line(&line);
    }

    fn store_word(&mut self, s: &Step, place: &str, real: bool) {
        let word = s.d as usize;
        let value = if real || (s.handler.fit == "Whole" && self.kept_real(word)) {
            format!("{}.to_bits()", self.real_of(word).fitted(s.handler.fit).wide)
        } else {
            format!("{} as u64", fit(s.handler.fit, &self.int(word)))
        };
        self.line(&format!("{place} = {value};"));
    }

    // Calls the function's compiled code, its arguments and result passed as the host passes its own. What has none, or is
    // nothing to call, is left to the handler
    fn call(&mut self, i: usize, s: &Step, names: &Names) -> bool {
        let count = self.steps.len();
        let delegated = matches!(s.kind(), HandlerKind::CallDelegate | HandlerKind::CallDelegateReal);
        let real = matches!(s.kind(), HandlerKind::CallReal | HandlerKind::CallDelegateReal);
        let next = s.taken.unwrap_or(i + 1);
        let place = if self.framed { format!("f.add({})", self.frame) } else { "f".to_string() };
        let threw = s.not_taken.map_or("return 0;".to_string(), |caught| format!("ForgeCompiled::caught(x, f); {}", go(caught)));
        let check = format!("if ForgeCompiled::threw(x) {{ {threw} }}");
        let given = &s.arguments[usize::from(delegated)..];
        let values: String = given.iter().map(|&word| format!(", {}", self.int(word))).collect();
        if !delegated && !s.r#virtual && s.callee == self.number {
            // Itself: there is nothing to look up
            self.line(&format!("{{ let r = d{}(x, t, {place}{values}); {check}", self.name));
            if !self.is_discard(s.a) {
                self.load_word(s, "(r as u64)", real);
            }
            self.line("}");
            return self.end(i, next);
        }

        let callee = if delegated {
            format!("ForgeCompiled::delegated({} as *mut u64)", self.int(s.arguments[0]))
        } else if s.r#virtual {
            format!("ForgeCompiled::target(c.add({i}), {} as *mut u64)", self.int(s.arguments[0]))
        } else {
            format!("ForgeCompiled::callee(c.add({i}))")
        };
        self.line(&format!("{{ let u = {callee}; let p = ForgeCompiled::direct(u);"));
        let through = |count: usize| format!("std::mem::transmute::<*const (), {}>(p)", signature(count));
        self.line("if !p.is_null() {");
        let called = format!("{}(x, u, {place}{values})", through(given.len()));
        let known = names.get(&s.callee).filter(|known| !delegated && !s.r#virtual && known.parameters == given.len());
        self.line(&match known {
            // Another function may be called from the same code in another script
            Some(Known { name, quiet, .. }) => {
                let direct = format!("d{name}(x, u, {place}{values})");
                let direct = if *quiet { direct } else { format!("let r = {direct}; {check} r") };
                format!("let r = if p == d{name} as *const () {{ {direct} }} else {{ let r = {called}; {check} r }};")
            }
            None if delegated => {
                // What it captured comes first
                let captured = format!("*({} as *mut i64).add(1)", self.int(s.arguments[0]));
                let with = format!("{}(x, u, {place}, {captured}{values})", through(given.len() + 1));
                format!("let r = if {captured} != 0 {{ {with} }} else {{ {called} }}; {check}")
            }
            None => format!("let r = {called}; {check}"),
        });
        if !self.is_discard(s.a) {
            self.load_word(s, "(r as u64)", real);
        }
        self.line("} else {");
        let stored = self.stored(s.used());
        self.line(&format!("{}{stored}if ForgeCompiled::call(c, {count}, {i}, f) != c.add({next}) {{ {} }}", self.frame(i), Self::out(s)));
        if self.is_local(s.a) {
            self.line(&format!("w{} = {};", s.a, self.loaded(s.a)));
        }
        self.line("} }");
        self.end(i, next)
    }

    // An instruction run by its handler, its operands in the frame for it and its result taken from there
    fn handled(&mut self, i: usize, s: &Step) {
        let count = self.steps.len();
        let stale: Vec<usize> = s
            .used()
            .into_iter()
            .filter(|&word| if self.is_constant(word) { !self.opaque } else { self.is_local(word) && has(&self.dirty[i], word) })
            .collect();
        let stored = self.stored(stale);
        self.line(&stored);
        let out = Self::out(s);
        if !s.skips() {
            self.line(&format!("if ForgeCompiled::step(c, {count}, {i}, f) != c.add({}) {{ {out} }}", i + 1));
        } else {
            // Past the next instruction when the handler did what that one does
            self.line(&format!("{{ let n = ForgeCompiled::step(c, {count}, {i}, f);"));
            if i + 2 < count {
                self.line(&format!("if n == c.add({}) {{", i + 2));
                self.load(i + 2, s);
                self.line(&format!("{} }}", go(i + 2)));
            }
            self.line(&format!("if n != c.add({}) {{ {out} }} }}", i + 1));
        }
        if i + 1 < count && s.kind() != HandlerKind::Override {
            self.load(i + 1, s);
        }
    }

    fn load(&mut self, next: usize, s: &Step) {
        for &word in &s.writes {
            if self.is_local(word) && has(&self.live[next], word) {
                self.line(&format!("w{word} = {};", self.loaded(word)));
            }
        }
    }

    // An instruction only its handler describes: the frame brought up to date, the handler run, what is read later
    // loaded again. Somewhere this code does not expect, the rest of the function goes on as instructions
    fn opaque(&mut self, i: usize) {
        let count = self.steps.len();
        let stored = self.stored((0..self.frame).filter(|&word| has(&self.dirty[i], word)));
        self.line(&stored);
        self.line(&format!("{{ let n = ForgeCompiled::step(c, {count}, {i}, f);"));
        let after = self.after(i);
        for word in 0..self.frame {
            if has(&after, word) && self.is_local(word) {
                self.line(&format!("w{word} = {};", self.loaded(word)));
            }
        }

        self.line(&if i + 1 < count { format!("if n != c.add({}) {{", i + 1) } else { "{".to_string() });
        self.line("if n.is_null() { return ForgeCompiled::out(x, f); }");
        for next in self.next(i).into_iter().filter(|&next| next != i + 1).collect::<BTreeSet<_>>() {
            self.line(&format!("if n == c.add({next}) {{ {} }}", go(next)));
        }
        self.line(&format!("ForgeCompiled::resume(c, {count}, n, f);\nreturn ForgeCompiled::out(x, f);\n}} }}"));
    }
}

/// The type of a function's code with this many parameters.
fn signature(parameters: usize) -> String {
    format!("unsafe fn(*mut ForgeContext, *mut ForgeCallee, *mut u64{}) -> i64", ", i64".repeat(parameters))
}

fn go(target: usize) -> String {
    format!("{GO}{target}{GO}")
}

fn literal(value: i64) -> String {
    match value {
        i64::MIN => "i64::MIN".to_string(),
        _ if value < 0 => format!("({value}i64)"),
        _ => format!("{value}i64"),
    }
}

fn real_literal(bits: u64) -> String {
    let value = f64::from_bits(bits);
    if !value.is_finite() || (value == 0.0 && value.is_sign_negative()) {
        format!("f64::from_bits(0x{bits:X}u64)")
    } else if value < 0.0 {
        format!("({value:?}f64)")
    } else {
        format!("{value:?}f64")
    }
}

// Whether a real's bits are exactly those of a float
fn is_single(bits: u64) -> bool {
    (f64::from_bits(bits) as f32 as f64).to_bits() == bits
}

fn single_literal(bits: u64) -> String {
    let value = f64::from_bits(bits) as f32;
    if !value.is_finite() || (value == 0.0 && value.is_sign_negative()) {
        format!("f32::from_bits(0x{:X}u32)", value.to_bits())
    } else if value < 0.0 {
        format!("({value:?}f32)")
    } else {
        format!("{value:?}f32")
    }
}

fn flag(test: &str) -> String {
    format!("(({test}) as i64)")
}

fn fit(width: &str, value: &str) -> String {
    match width {
        "Int32Wide" => format!("({value} as i32 as i64)"),
        "ByteWide" => format!("({value} as u8 as i64)"),
        "CharWide" => format!("({value} as u16 as i64)"),
        _ => value.to_string(),
    }
}

fn element_type(element: &str) -> &'static str {
    match element {
        "ByteElement" => "u8",
        "IntElement" => "i32",
        _ => "i64",
    }
}

// As the operations of ForgeOps
fn operation(name: &str, a: &str, b: &str) -> String {
    match name {
        "AddI" => format!("{a}.wrapping_add({b})"),
        "SubI" => format!("{a}.wrapping_sub({b})"),
        "MulI" => format!("{a}.wrapping_mul({b})"),
        "DivI" => format!("{a}.wrapping_div({b})"),
        "RemI" => format!("{a}.wrapping_rem({b})"),
        "AndI" => format!("({a} & {b})"),
        "OrI" => format!("({a} | {b})"),
        "XorI" => format!("({a} ^ {b})"),
        "ShlI" => format!("{a}.wrapping_shl({b} as u32)"),
        "ShrI" => format!("{a}.wrapping_shr({b} as u32)"),
        "UshrI" => format!("(({a} as u64).wrapping_shr({b} as u32) as i64)"),
        "Shl32" => format!("(({a} as i32).wrapping_shl({b} as u32) as i64)"),
        "Shr32" => format!("(({a} as i32).wrapping_shr({b} as u32) as i64)"),
        "Ushr32" => format!("(({a} as u32).wrapping_shr({b} as u32) as i32 as i64)"),
        "AddR" => format!("({a} + {b})"),
        "SubR" => format!("({a} - {b})"),
        "MulR" => format!("({a} * {b})"),
        "DivR" => format!("({a} / {b})"),
        "RemR" => format!("({a} % {b})"),
        _ => unreachable!("no host code for {name}"),
    }
}

fn test(name: &str, a: &str, b: &str) -> String {
    let sign = match &name[..2] {
        "Lt" => "<",
        "Le" => "<=",
        "Gt" => ">",
        "Ge" => ">=",
        "Eq" => "==",
        _ => "!=",
    };
    format!("{a} {sign} {b}")
}

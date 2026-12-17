// The statics live behind raw pointers, as the C#'s static fields; read and written in place
#![allow(dangerous_implicit_autorefs)]

use std::collections::HashMap;

use crate::forge::forge_cells::ForgeCells;
use crate::forge::forge_arrays::ForgeArrays;
use crate::forge::forge_foreign::ForgeForeign;
use crate::forge::forge_json_objects::ShapeSweep;
use crate::forge::forge_limits::ForgeLimits;
use crate::forge::forge_properties::ForgeProperties;
use crate::forge::forge_roots::ForgeRoots;
use crate::forge::forge_runtime::{ForgeCallee, ForgeGlobal, ForgeStack};
use crate::forge::forge_strings::ForgeTemporaries;
use crate::forge::forge_types::ForgeTypes;

/// Sweeper, ASL's own heap and garbage collector: every object, array and string Forge makes, none of
/// them known to the host runtime.
///
/// Every block starts with a header word: its kind (object, array, string) and what the collector needs
/// to scan it (a class id, or how an array's elements are kept), a mark bit, and a bit for blocks that
/// are never collected (a function's string constants). A reference is the block's address; null is 0.
///
/// Small blocks come from pages of one size each, aligned to what they take: an allocation takes the next cell
/// of that size's run of free ones, side by side and cleared together. Large ones are allocated alone.
///
/// The collector is a precise mark and sweep that never moves anything. Its roots are the frames on
/// Forge's stack — each function says which of its words hold references (ForgeCallee.ReferenceWords) —
/// and the static fields of every module. What a frame holds may point inside a block (a struct in an object's
/// or an array's own words, a field handed out by address): the page it is on, or the large block it is in, says
/// which. A word of the heap never does. It runs when enough has been allocated since the last time,
/// from the allocation that tips it over, before that allocation is made.
///
/// The sweep is lazy, as Go's and Boehm's are: a collection marks, counts what it reached (a small
/// block's size class rides in its header) and sweeps only the large blocks; a page of small ones is
/// swept a run at a time, by the allocation that needs the next one. A pause is the mark,
/// and the sweep is spread over the allocations after it, on cells about to be used anyway.
pub struct Sweeper;

// The C# class's static fields
struct SweeperStatics {
    // A run of free cells for each size, and the size's pages (the address of each)
    runs: [Run; CELL_WORDS.len()],
    pages: Vec<Vec<usize>>,
    large: Vec<(usize, i64, i64)>,

    // Every page by its address, open addressing: the page's number (0 for none), and its size class. What finds the
    // block an address is inside
    page_keys: Vec<usize>,
    page_sizes: Vec<u8>,
    page_count: usize,

    // The large blocks in order of address (where each starts and ends), made by the first mark of a collection that asks
    large_sorted: Vec<(usize, usize)>,
    is_large_sorted: bool,

    // Large blocks a collection freed, kept by size (sixteen buckets per doubling) for the next ones: a
    // frame that makes the same big lists every time takes them back instead of asking the system for
    // fresh, faulting pages; up to LargeKeptLimit bytes
    large_kept: HashMap<i64, Vec<usize>>,
    static_roots: Vec<(usize, usize, i32)>,
    mark_stack: Vec<usize>,
    embedded_marks: Vec<usize>,
    large_kept_bytes: i64,
    allocated: i64,

    // What marking counts: the bytes of the owner whose blocks it is meeting, and of all
    kept_owner: i32,
    kept_bytes: i64,
    marked: i64,
    total: i64,
    allocations: i64,
    threshold: i64,

    // The budget: bytes one owner may still take before a limit or the next collection could be reached,
    // worked out on the slow path, so the fast one is a single compare; what it has taken is counted
    // against the owner (ForgeLimits) when the budget is worked out again
    budget_owner: i32,
    budget: i64,
    budget_given: i64,
    forced_threshold: Option<i64>,
    collections: i32,
    live: i64,
    peak_live: i64,
}

static STATICS: ForgeGlobal<SweeperStatics> = ForgeGlobal::new(|| SweeperStatics {
    runs: Run::ALL,
    pages: (0..CELL_WORDS.len()).map(|_| Vec::new()).collect(),
    large: Vec::new(),
    page_keys: vec![0; 256],
    page_sizes: vec![0; 256],
    page_count: 0,
    large_sorted: Vec::new(),
    is_large_sorted: false,
    large_kept: HashMap::new(),
    static_roots: Vec::new(),
    mark_stack: Vec::new(),
    embedded_marks: Vec::new(),
    large_kept_bytes: 0,
    allocated: 0,
    kept_owner: -1,
    kept_bytes: 0,
    marked: 0,
    total: 0,
    allocations: 0,
    threshold: 16 << 20,
    budget_owner: -1,
    budget: 0,
    budget_given: 0,
    forced_threshold: None,
    collections: 0,
    live: 0,
    peak_live: 0,
});

const PAGE_SHIFT: u32 = 14;
const PAGE_BYTES: usize = 1 << PAGE_SHIFT;
const LARGEST_CELL_WORDS: i64 = 256;
const LARGE_KEPT_LIMIT: i64 = 64 << 20;
const LARGEST_KEPT: i64 = 16 << 20;
const CELL_WORDS: [i64; 18] = [2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 24, 32, 48, 64, 96, 128, 192, 256];
static CLASS_OF_WORDS: [u8; 257] = Sweeper::make_classes();

// A small block's size class (plus one; 0 for a large block), in the five bits above PropertiesBit:
// what marking counts it as
const CLASS_SHIFT: u32 = 43;

// What large blocks are allocated with (their size is kept with them in `large`)
const LARGE_ALIGN: usize = 16;

impl Sweeper {
    pub const KIND_OBJECT: u64 = 1;
    pub const KIND_ARRAY: u64 = 2;
    pub const KIND_STRING: u64 = 3;
    pub const KIND_BOX: u64 = 4;
    pub const KIND_DELEGATE: u64 = 5;
    pub const KIND_FOREIGN: u64 = 8;

    /// A struct header inside another allocation; its preceding word points to that owner.
    pub const EMBEDDED_BIT: u64 = 1u64 << 39;

    /// An allocation whose embedded structs have dynamic property storage to release with it.
    pub const EMBEDDED_PROPERTIES_BIT: u64 = 1u64 << 38;
    pub const MARK_BIT: u64 = 1u64 << 40;
    pub const IMMORTAL_BIT: u64 = 1u64 << 41;
    pub const PROPERTIES_BIT: u64 = 1u64 << 42;

    /// Where a block's owner (the script that made it, ForgeLimits) sits in its header: the top
    /// 16 bits, which nothing else uses.
    pub const OWNER_SHIFT: u32 = 48;

    // An array's info: how wide its elements are, and whether they are references
    pub const ARRAY_OF_REFERENCES: u64 = 1u64 << 8;

    /// An array whose elements are plain structs, each its words and nothing more: how many is the array's width.
    pub const ARRAY_OF_STRUCTS: u64 = 1u64 << 9;

    /// How many collections have run.
    pub fn collections() -> i32 {
        unsafe { (*STATICS.get()).collections }
    }

    /// Bytes held after the last collection.
    pub fn live() -> i64 {
        unsafe { (*STATICS.get()).live }
    }

    /// Every byte allocated since the process started.
    pub fn allocated() -> i64 {
        unsafe {
            let s = STATICS.get();
            (*s).total + (*s).allocated + (*s).budget_given - (*s).budget
        }
    }

    /// How many heap allocations scripts have made, including arrays allocated as one slab.
    pub fn allocations() -> i64 {
        unsafe { (*STATICS.get()).allocations }
    }

    /// The most bytes held after any collection.
    pub fn peak_live() -> i64 {
        unsafe { (*STATICS.get()).peak_live }
    }

    /// The largest immediately reusable large block, or zero; for heap diagnostics.
    pub fn largest_cached_large_room() -> i64 {
        unsafe { (*STATICS.get()).large_kept.iter().filter(|(_, blocks)| !blocks.is_empty()).map(|(&room, _)| room).max().unwrap_or(0) }
    }

    /// The room a large block of this many bytes is given.
    ///
    /// Sixteen equal buckets between successive powers of two keep slack below 1/16 of the
    /// request. In particular, an array header must not double a power-of-two payload's room.
    /// Oversized blocks still have exact room and are never cached, as before.
    pub fn large_room(bytes: i64) -> i64 {
        if bytes > LARGEST_KEPT {
            return bytes;
        }

        let quantum = ((bytes as u64).next_power_of_two() >> 5) as i64;
        (bytes + quantum - 1) & -quantum
    }

    /// For tests: collect after this many bytes instead of the usual threshold.
    pub fn forced_threshold() -> Option<i64> {
        unsafe { (*STATICS.get()).forced_threshold }
    }

    /// Sets [`forced_threshold`](Sweeper::forced_threshold).
    pub fn set_forced_threshold(value: Option<i64>) {
        Sweeper::rebudget();
        unsafe { (*STATICS.get()).forced_threshold = value };
    }

    #[inline(always)]
    pub const fn header(kind: u64, info: u64) -> u64 {
        (kind << 32) | info
    }

    #[inline(always)]
    pub const fn kind_of(header: u64) -> u64 {
        (header >> 32) & 0x3F
    }

    /// A zeroed block of this many words, its header written; may collect first.
    ///
    /// `frame`: the frame allocating, the innermost one, where the walk of the stack ends. `words`: its
    /// size in words, the header included. `header`: its header.
    #[inline(always)]
    pub unsafe fn allocate(frame: *mut u64, words: i64, header: u64) -> *mut u64 {
        if words > LARGEST_CELL_WORDS {
            return Sweeper::allocate_large(frame, words, header);
        }

        let size = CLASS_OF_WORDS[words.max(0) as usize] as usize;
        Sweeper::small(frame, Sweeper::owner_of(frame), words * 8, size, header | ((size + 1) as u64) << CLASS_SHIFT)
    }

    /// Whose a block is: the script whose code is running, counted against its limit and everyone's.
    #[inline(always)]
    unsafe fn owner_of(frame: *mut u64) -> i32 {
        if !frame.is_null() && *frame.add(ForgeStack::CALLEE_WORD) != 0 {
            (*(*frame.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee)).owner
        } else {
            0
        }
    }

    #[inline(always)]
    unsafe fn small(frame: *mut u64, owner: i32, bytes: i64, size: usize, header: u64) -> *mut u64 {
        let s = STATICS.get();
        if owner == (*s).budget_owner && bytes <= (*s).budget {
            (*s).budget -= bytes;
        } else {
            Sweeper::spend(frame, owner, bytes);
        }

        (*s).allocations += 1;
        let run = (*s).runs.as_mut_ptr().add(size);
        let mut block = (*run).next;
        if block == (*run).end {
            block = Sweeper::refill(run, size);
        }

        (*run).next = block.add((*run).cell);
        *block = header | (owner as u64) << Sweeper::OWNER_SHIFT;
        block
    }

    #[inline(never)]
    unsafe fn allocate_large(frame: *mut u64, words: i64, header: u64) -> *mut u64 {
        let s = STATICS.get();
        let bytes = words * 8;
        let owner = Sweeper::owner_of(frame);
        if owner == (*s).budget_owner && bytes <= (*s).budget {
            (*s).budget -= bytes;
        } else {
            Sweeper::spend(frame, owner, bytes);
        }

        (*s).allocations += 1;
        let block: *mut u64;
        let rounded = Sweeper::large_room(bytes);
        let kept = (*s).large_kept.get_mut(&rounded).and_then(|k| k.pop());
        if let Some(kept) = kept {
            block = kept as *mut u64;
            (*s).large_kept_bytes -= rounded;
            std::ptr::write_bytes(block as *mut u8, 0, rounded as usize);
        } else {
            let layout = std::alloc::Layout::from_size_align(rounded as usize, LARGE_ALIGN).unwrap();
            block = std::alloc::alloc_zeroed(layout) as *mut u64;
            if block.is_null() {
                std::alloc::handle_alloc_error(layout);
            }
        }

        (*s).large.push((block as usize, bytes, rounded));
        *block = header | (owner as u64) << Sweeper::OWNER_SHIFT;
        block
    }

    /// Drops the budget (a limit or the threshold changed): the next allocation works it out again.
    pub fn rebudget() {
        unsafe {
            let s = STATICS.get();
            let spent = (*s).budget_given - (*s).budget;
            (*s).allocated += spent;
            if (*s).budget_owner >= 0 {
                ForgeLimits::spent((*s).budget_owner, spent);
            }

            (*s).budget_owner = -1;
            (*s).budget = 0;
            (*s).budget_given = 0;
        }
    }

    /// Statics to treat as roots: their words, and which of them hold references.
    pub unsafe fn add_roots(words: *mut u64, references: *mut i32, count: i32) {
        if count > 0 {
            (*STATICS.get()).static_roots.push((words as usize, references as usize, count));
        }
    }

    /// Statics no longer to treat as roots (their module is gone).
    pub unsafe fn remove_roots(words: *mut u64) {
        (*STATICS.get()).static_roots.retain(|r| r.0 != words as usize);
    }

    /// Marks everything reachable from the roots and frees the rest.
    ///
    /// `frame`: the innermost frame on Forge's stack, or null when no run is in progress.
    pub unsafe fn collect(frame: *mut u64) {
        Self::collect_inner(frame, false);
    }

    /// Also reclaim generated types at a boundary where no partial decoder state is active.
    pub(crate) unsafe fn collect_shapes(frame: *mut u64) {
        Self::collect_inner(frame, true);
    }

    unsafe fn collect_inner(frame: *mut u64, collect_shapes: bool) {
        Sweeper::rebudget();
        let s = STATICS.get();
        (*s).collections += 1;

        // What the last one left unswept, finished first: its marks cleared before these are made
        for size in 0..CELL_WORDS.len() {
            Sweeper::finish_sweep(size);
        }

        // Nothing left over from a collection something interrupted
        (*s).mark_stack.clear();
        (*s).marked = 0;
        (*s).kept_bytes = 0;
        (*s).is_large_sorted = false;
        ForgeLimits::recount();

        // The frames: from the bottom of the stack up to the one allocating, each right after the last
        if !frame.is_null() {
            let mut at = ForgeStack::base();
            while at <= frame {
                let callee = *at.add(ForgeStack::CALLEE_WORD) as *mut ForgeCallee;
                for i in 0..(*callee).reference_count as usize {
                    Sweeper::mark_held(*at.add(*(*callee).reference_words.add(i) as usize));
                }

                at = at.add((*callee).frame_words as usize);
            }
        }

        for held in ForgeRoots::all() {
            Sweeper::mark_held(held as u64);
        }

        for held in ForgeProperties::roots() {
            Sweeper::mark(held as u64);
        }

        for held in ForgeTemporaries::all().clone() {
            Sweeper::mark_held(held as u64);
        }

        let roots = (*s).static_roots.clone();
        for (words, references, count) in roots {
            for i in 0..count as usize {
                Sweeper::mark(*(words as *mut u64).add(*(references as *mut i32).add(i) as usize));
            }
        }

        let mut shapes = if collect_shapes { ShapeSweep::begin() } else { None };
        Sweeper::drain(shapes.as_mut());
        Sweeper::counted(s);
        if let Some(shapes) = shapes { shapes.finish(); }

        // Embedded headers are not swept separately: their owner's allocation is. Clear their marks
        // now, while every owner reached through an interior pointer is still known live.
        for &marked in (*s).embedded_marks.iter() {
            *(marked as *mut u64) &= !Sweeper::MARK_BIT;
        }

        (*s).embedded_marks.clear();

        // A host object's block not reached lets its object go now, not when its page is swept: until
        // then the host could hand the same object in again and be given the dead block
        ForgeForeign::release_unmarked();
        (*s).live = (*s).marked + Sweeper::sweep_large();
        for size in 0..CELL_WORDS.len() {
            let run = (*s).runs.as_mut_ptr().add(size);
            (*run).next = std::ptr::null_mut();
            (*run).end = std::ptr::null_mut();
            (*run).page = 0;
            (*run).at = 0;
        }

        (*s).peak_live = (*s).peak_live.max((*s).live);
        (*s).total += (*s).allocated;
        (*s).allocated = 0;
        (*s).threshold = (16i64 << 20).max((*s).live * 2);
    }

    // The slow path of an allocation: the budget's bytes counted, the limits and the threshold looked at
    // (collecting first when one is reached, as every allocation once did), and a new budget given
    #[inline(never)]
    unsafe fn spend(frame: *mut u64, owner: i32, bytes: i64) {
        Sweeper::rebudget();
        let s = STATICS.get();
        if ForgeLimits::over(owner, bytes, (*s).live, (*s).allocated) {
            Sweeper::collect(frame);
            ForgeLimits::still_over(owner, bytes, (*s).live);
            ForgeLimits::over(owner, bytes, (*s).live, 0);
        } else if (*s).allocated + bytes > (*s).forced_threshold.unwrap_or((*s).threshold) {
            Sweeper::collect(frame);
        }

        // What it may take from here before the threshold, everyone's limit or its own could be reached
        let mut room = (*s).forced_threshold.unwrap_or((*s).threshold) - ((*s).allocated + bytes);
        room = room.min(ForgeLimits::heap_limit() - (*s).live - ((*s).allocated + bytes));
        room = room.min(ForgeLimits::room_of(owner));
        (*s).allocated += bytes;
        (*s).budget_owner = owner;
        (*s).budget = room.max(0);
        (*s).budget_given = (*s).budget;
    }

    // Marks the block a frame's word points at, or inside. What points at none (a struct kept in a frame, a static, a
    // string constant) keeps nothing alive
    unsafe fn mark_held(word: u64) {
        let word = word & !ForgeCells::NARROW;
        if word == 0 {
            return;
        }

        let s = STATICS.get();
        let page = word as usize >> PAGE_SHIFT;
        let room = (*s).page_keys.len();
        let mut at = Sweeper::slot_of(page, room);
        while (*s).page_keys[at] != 0 && (*s).page_keys[at] != page {
            at = (at + 1) & (room - 1);
        }

        let block = if (*s).page_keys[at] == page {
            let run = (*s).runs.as_ptr().add((*s).page_sizes[at] as usize);
            let cell = (word as usize & (PAGE_BYTES - 1)) / 8 / (*run).cell;
            if cell >= (*run).cells {
                return;
            }

            ((page << PAGE_SHIFT) as *mut u64).add(cell * (*run).cell)
        } else {
            Sweeper::large_holding(word as usize)
        };

        if !block.is_null() && *block != 0 {
            Sweeper::mark(block as u64);
        }
    }

    #[inline(always)]
    fn slot_of(page: usize, room: usize) -> usize {
        ((page as u64).wrapping_mul(0x9E3779B97F4A7C15) >> 32) as usize & (room - 1)
    }

    unsafe fn large_holding(word: usize) -> *mut u64 {
        let s = STATICS.get();
        if !(*s).is_large_sorted {
            (*s).is_large_sorted = true;
            (*s).large_sorted.clear();
            (*s).large_sorted.extend((*s).large.iter().map(|&(block, bytes, _)| (block, block + bytes as usize)));
            (*s).large_sorted.sort_unstable();
        }

        let after = (*s).large_sorted.partition_point(|&(start, _)| start <= word);
        match after.checked_sub(1).map(|i| (*s).large_sorted[i]) {
            Some((start, end)) if word < end => start as *mut u64,
            _ => std::ptr::null_mut(),
        }
    }

    // A new page, findable by any address in it
    unsafe fn make_page(size: usize) -> *mut u64 {
        fn put(keys: &mut [usize], sizes: &mut [u8], page: usize, size: u8) {
            let mut at = Sweeper::slot_of(page, keys.len());
            while keys[at] != 0 {
                at = (at + 1) & (keys.len() - 1);
            }

            keys[at] = page;
            sizes[at] = size;
        }

        let s = STATICS.get();
        if (*s).page_count * 2 >= (*s).page_keys.len() {
            let room = (*s).page_keys.len() * 2;
            let keys = std::mem::replace(&mut (*s).page_keys, vec![0; room]);
            let sizes = std::mem::replace(&mut (*s).page_sizes, vec![0; room]);
            for (&page, &size) in keys.iter().zip(&sizes) {
                if page != 0 {
                    put(&mut (*s).page_keys, &mut (*s).page_sizes, page, size);
                }
            }
        }

        let layout = std::alloc::Layout::from_size_align(PAGE_BYTES, PAGE_BYTES).unwrap();
        let made = std::alloc::alloc_zeroed(layout) as *mut u64;
        if made.is_null() {
            std::alloc::handle_alloc_error(layout);
        }

        put(&mut (*s).page_keys, &mut (*s).page_sizes, made as usize >> PAGE_SHIFT, size as u8);
        (*s).page_count += 1;
        made
    }

    #[inline(always)]
    unsafe fn mark(word: u64) {
        let block = word as *mut u64;
        if block.is_null() || (*block & (Sweeper::MARK_BIT | Sweeper::IMMORTAL_BIT)) != 0 {
            return;
        }

        let s = STATICS.get();
        let header = *block;
        if (header & Sweeper::EMBEDDED_BIT) != 0 {
            Sweeper::mark_embedded(block);
            return;
        }

        *block = header | Sweeper::MARK_BIT;
        let size = ((header >> CLASS_SHIFT) & 31) as usize;
        if size != 0 {
            let owner = (header >> Sweeper::OWNER_SHIFT) as i32;
            if owner != (*s).kept_owner {
                Sweeper::counted(s);
                (*s).kept_owner = owner;
            }

            (*s).kept_bytes += CELL_WORDS[size - 1] * 8;
        }

        (*s).mark_stack.push(block as usize);
    }

    // What was marked of one owner's, counted as its own (blocks of one owner come together)
    unsafe fn counted(s: *mut SweeperStatics) {
        if (*s).kept_bytes != 0 {
            (*s).marked += (*s).kept_bytes;
            ForgeLimits::kept((*s).kept_owner, (*s).kept_bytes);
            (*s).kept_bytes = 0;
        }
    }

    // A struct with a header of its own inside another block: it keeps the whole block alive, and is scanned as any
    // object is without being counted as an allocation.
    #[inline(never)]
    unsafe fn mark_embedded(block: *mut u64) {
        let s = STATICS.get();
        Sweeper::mark(*block.sub(1));
        *block |= Sweeper::MARK_BIT;
        (*s).embedded_marks.push(block as usize);
        (*s).mark_stack.push(block as usize);
    }

    // Follows the references of everything marked, until nothing new is
    unsafe fn drain(mut shapes: Option<&mut ShapeSweep>) {
        let s = STATICS.get();
        while let Some(top) = (*s).mark_stack.pop() {
            let block = top as *mut u64;
            let header = *block;
            if (header & Sweeper::PROPERTIES_BIT) != 0 {
                Sweeper::mark(ForgeProperties::storage(block) as u64);
            }

            match Sweeper::kind_of(header) {
                Sweeper::KIND_OBJECT => {
                    let id = (header & 0xFFFFFFFF) as usize;
                    if let Some(sweep) = shapes.as_deref_mut() {
                        if let Some(shape) = ForgeTypes::find(id as i32) { sweep.mark(shape); }
                    }
                    let info = ForgeTypes::infos().add(id);
                    for i in 0..(*info).reference_count as usize {
                        Sweeper::mark(*block.add(*(*info).reference_words.add(i) as usize));
                    }
                }

                // A delegate: its target is a reference, its callee is code
                Sweeper::KIND_DELEGATE => Sweeper::mark(*block.add(1)),

                Sweeper::KIND_ARRAY if (header & Sweeper::ARRAY_OF_STRUCTS) != 0 => {
                    if let Some(sweep) = shapes.as_deref_mut() {
                        if let Some(element) = ForgeArrays::declared_element(header) { sweep.mark_element(element); }
                    }

                    let info = ForgeTypes::infos().add(ForgeArrays::struct_of(header) as usize);
                    let words = std::slice::from_raw_parts((*info).reference_words, (*info).reference_count as usize);
                    if !words.is_empty() {
                        // (A struct with a reference in it takes whole words)
                        let stride = (*info).bytes as usize / 8;
                        let mut element = block.add(1);
                        for _ in 0..*block.add(1) {
                            for &word in words {
                                Sweeper::mark(*element.add(word as usize));
                            }

                            element = element.add(stride);
                        }
                    }
                }

                Sweeper::KIND_ARRAY if (header & Sweeper::ARRAY_OF_REFERENCES) != 0 => {
                    if let Some(sweep) = shapes.as_deref_mut() {
                        if let Some(element) = ForgeArrays::declared_element(header) { sweep.mark_element(element); }
                    }
                    let length = *block.add(1) as i64;
                    for i in 0..length as usize {
                        Sweeper::mark(*block.add(2 + i));
                    }
                }

                _ => {}
            }
        }
    }

    // The next run of free cells of a size, cleared: from the pages the last collection left unswept, a run at a time,
    // else a new page, all of it free
    #[inline(never)]
    unsafe fn refill(run: *mut Run, size: usize) -> *mut u64 {
        let s = STATICS.get();
        let cell = (*run).cell;
        let dynamic = Sweeper::PROPERTIES_BIT | Sweeper::EMBEDDED_PROPERTIES_BIT;
        while (*run).page < (&(*s).pages)[size].len() {
            let start = (&(*s).pages)[size][(*run).page] as *mut u64;
            let end = start.add((*run).cells * cell);
            let mut at = start.add((*run).at * cell);

            // The cells reached are kept, unmarked for the next collection
            while at < end && *at & Sweeper::MARK_BIT != 0 {
                *at &= !Sweeper::MARK_BIT;
                at = at.add(cell);
            }

            let free = at;
            while at < end && *at & Sweeper::MARK_BIT == 0 {
                if *at & dynamic != 0 {
                    ForgeProperties::forget(at);
                }

                at = at.add(cell);
            }

            if at == end {
                (*run).page += 1;
                (*run).at = 0;
            } else {
                (*run).at = at.offset_from(start) as usize / cell;
            }

            if free == at {
                continue;
            }

            std::ptr::write_bytes(free, 0, at.offset_from(free) as usize);
            (*run).end = at;
            (*run).next = free;
            return free;
        }

        let made = Sweeper::make_page(size);
        (&mut (*s).pages)[size].push(made as usize);
        (*run).page = (&(*s).pages)[size].len();
        (*run).at = 0;
        (*run).end = made.add((*run).cells * cell);
        (*run).next = made;
        made
    }

    // The marks the last collection left, cleared on the pages not swept since; what they free is found by the next
    unsafe fn finish_sweep(size: usize) {
        let s = STATICS.get();
        let run = (*s).runs.as_mut_ptr().add(size);
        while (*run).page < (&(*s).pages)[size].len() {
            let start = (&(*s).pages)[size][(*run).page] as *mut u64;
            for c in (*run).at..(*run).cells {
                let block = start.add(c * (*run).cell);
                if *block & Sweeper::MARK_BIT != 0 {
                    *block &= !Sweeper::MARK_BIT;
                } else if *block & (Sweeper::PROPERTIES_BIT | Sweeper::EMBEDDED_PROPERTIES_BIT) != 0 {
                    ForgeProperties::forget(block);
                    *block = 0;
                }
            }

            (*run).page += 1;
            (*run).at = 0;
        }
    }

    // Frees the large blocks not marked and unmarks the rest; answers the bytes those hold
    unsafe fn sweep_large() -> i64 {
        let s = STATICS.get();
        let mut live = 0i64;
        let mut i = (*s).large.len();
        while i > 0 {
            i -= 1;
            let (address, bytes, room) = (*s).large[i];
            let block = address as *mut u64;
            if (*block & Sweeper::MARK_BIT) != 0 {
                *block &= !Sweeper::MARK_BIT;
                live += bytes;
                ForgeLimits::kept((*block >> Sweeper::OWNER_SHIFT) as i32, bytes);
                continue;
            }

            if (*block & (Sweeper::PROPERTIES_BIT | Sweeper::EMBEDDED_PROPERTIES_BIT)) != 0 {
                ForgeProperties::forget(block);
            }

            let size = room;
            if size <= LARGEST_KEPT && (*s).large_kept_bytes + size <= LARGE_KEPT_LIMIT {
                (*s).large_kept.entry(size).or_default().push(block as usize);
                (*s).large_kept_bytes += size;
            } else {
                std::alloc::dealloc(block as *mut u8, std::alloc::Layout::from_size_align(size as usize, LARGE_ALIGN).unwrap());
            }

            (*s).large.swap_remove(i);
        }

        live
    }

    const fn make_classes() -> [u8; 257] {
        let mut classes = [0u8; 257];
        let mut size = 0usize;
        let mut words = 0i64;
        while words <= LARGEST_CELL_WORDS {
            while CELL_WORDS[size] < words {
                size += 1;
            }

            classes[words as usize] = size as u8;
            words += 1;
        }

        classes
    }
}

/// The cells of a size being handed out, and where the sweep goes on when they run out.
#[derive(Clone, Copy)]
struct Run {
    next: *mut u64,
    end: *mut u64,

    // The next page to sweep and the cell in it; the count of pages when all are swept
    page: usize,
    at: usize,

    // Words in a cell, and cells in a page
    cell: usize,
    cells: usize,
}

impl Run {
    const ALL: [Run; CELL_WORDS.len()] = {
        let mut all = [Run { next: std::ptr::null_mut(), end: std::ptr::null_mut(), page: 0, at: 0, cell: 0, cells: 0 }; CELL_WORDS.len()];
        let mut size = 0;
        while size < all.len() {
            all[size].cell = CELL_WORDS[size] as usize;
            all[size].cells = PAGE_BYTES / 8 / CELL_WORDS[size] as usize;
            size += 1;
        }

        all
    };
}

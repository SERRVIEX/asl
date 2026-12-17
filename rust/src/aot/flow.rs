use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};
use std::fmt::Write;

/// A jump to an instruction, as a method's text holds it until the blocks are laid out.
pub const GO: char = '\u{2}';

/// The same, the last thing its block does: nothing is written for it where the target follows.
pub const END: char = '\u{3}';

/// One straight run of instructions: its text, its jumps marked in it.
pub struct Block {
    pub at: usize,
    pub text: String,
}

/// Lays blocks that jump to each other out as nested blocks and loops: Rust has no `goto`.
///
/// Blocks that can reach each other become a `loop`, the rest are put in an order where every jump goes forward, out
/// of a labelled block that ends where its target begins. A loop entered in more than one place starts by going to the
/// one that was meant.
pub struct Flow {
    blocks: Vec<Block>,
    places: HashMap<usize, usize>,
    next: Vec<Vec<usize>>,

    // What a jump to each block is written as from where the writing is
    jumps: Vec<String>,
    dispatched: bool,
}

// One thing laid out after another: a block, a loop of several, or the start of a loop entered in several places
enum Item {
    Dispatch(Vec<usize>),
    Blocks { nodes: Vec<usize>, entries: Vec<usize>, loops: bool },
}

impl Flow {
    /// The body of a method of these blocks, the first the one it starts with; and whether it needs the variable `at`.
    pub fn write(blocks: Vec<Block>) -> (String, bool) {
        let places: HashMap<usize, usize> = blocks.iter().enumerate().map(|(i, block)| (block.at, i)).collect();
        let next = blocks
            .iter()
            .map(|block| {
                let mut targets: Vec<usize> = Self::targets(&block.text).map(|(at, _)| places[&at]).collect();
                targets.sort_unstable();
                targets.dedup();
                targets
            })
            .collect();
        let count = blocks.len();
        let mut flow = Flow { blocks, places, next, jumps: vec![String::new(); count], dispatched: false };
        let mut text = String::new();
        flow.region((0..count).collect(), &BTreeSet::new(), &[0], &mut text);
        (text, flow.dispatched)
    }

    // The instructions a text jumps to, and whether as the last thing it does
    pub fn targets(text: &str) -> impl Iterator<Item = (usize, bool)> + '_ {
        let marks = text.chars().filter(|c| matches!(*c, GO | END)).step_by(2);
        text.split([GO, END]).skip(1).step_by(2).zip(marks).map(|(at, mark)| (at.parse().expect("an instruction"), mark == END))
    }

    // `back`: the blocks a jump to goes round the loop this region is the body of. `entries`: where it is entered
    fn region(&mut self, nodes: Vec<usize>, back: &BTreeSet<usize>, entries: &[usize], out: &mut String) {
        let inside: BTreeSet<usize> = nodes.iter().copied().collect();
        let mut items = self.order(&nodes, &inside, back, entries);
        if back.len() > 1 {
            items.insert(0, Item::Dispatch(entries.to_vec()));
        }

        // Where each item's label opens: at the first that jumps to it
        let mut item_of: HashMap<usize, usize> = HashMap::new();
        for (i, item) in items.iter().enumerate() {
            if let Item::Blocks { nodes, .. } = item {
                for &node in nodes {
                    item_of.insert(node, i);
                }
            }
        }

        let mut from: Vec<Option<usize>> = vec![None; items.len()];
        let mut open = |target: usize, source: usize| {
            let start = from[target].get_or_insert(source);
            *start = source.min(*start);
        };
        for (i, item) in items.iter().enumerate() {
            match item {
                Item::Dispatch(entries) => entries.iter().for_each(|entry| open(item_of[entry], i)),
                Item::Blocks { nodes, loops, .. } => {
                    for &node in nodes {
                        for (at, last) in Self::targets(&self.blocks[node].text) {
                            let target = self.places[&at];
                            if !inside.contains(&target) || back.contains(&target) || item_of[&target] == i {
                                continue;
                            }
                            if !(last && !loops && item_of[&target] == i + 1) {
                                open(item_of[&target], i);
                            }
                        }
                    }
                }
            }
        }

        // Two blocks may not overlap without one holding the other: the later one opens earlier
        for target in 0..items.len() {
            while let Some(start) = from[target] {
                let crossed = (0..target).filter_map(|other| from[other].filter(|&opened| opened < start && start < other)).min();
                match crossed {
                    Some(earlier) => from[target] = Some(earlier),
                    None => break,
                }
            }
        }

        // What jumping to each is, from the items before it
        for item in &items {
            if let Item::Blocks { entries, .. } = item {
                for &entry in entries {
                    if !back.contains(&entry) {
                        let set = if entries.len() > 1 { format!("at = {entry}; ") } else { String::new() };
                        self.jumps[entry] = format!("{set}break 'b{};", entries[0]);
                    }
                }
            }
        }

        for i in 0..items.len() {
            if from[i].is_some() {
                out.push_str("}\n");
            }
            for target in (i + 1..items.len()).rev() {
                if from[target] == Some(i) {
                    if let Item::Blocks { entries, .. } = &items[target] {
                        let _ = writeln!(out, "'b{}: {{", entries[0]);
                    }
                }
            }

            match &items[i] {
                Item::Dispatch(entries) => {
                    self.dispatched = true;
                    out.push_str("match at {\n");
                    for (k, entry) in entries.iter().enumerate() {
                        let case = if k + 1 == entries.len() { "_".to_string() } else { entry.to_string() };
                        let _ = writeln!(out, "{case} => break 'b{entry},");
                    }
                    out.push_str("}\n");
                }
                Item::Blocks { nodes, loops: false, .. } => {
                    let follows = match items.get(i + 1) {
                        Some(Item::Blocks { nodes, entries, .. }) => Some((nodes, entries.len() > 1)),
                        _ => None,
                    };
                    self.block(nodes[0], follows, out);
                }
                Item::Blocks { nodes, entries, .. } => {
                    for &entry in entries {
                        let set = if entries.len() > 1 { format!("at = {entry}; ") } else { String::new() };
                        self.jumps[entry] = format!("{set}continue 'l{};", entries[0]);
                    }
                    let _ = writeln!(out, "'l{}: loop {{", entries[0]);
                    self.region(nodes.clone(), &entries.iter().copied().collect(), entries, out);
                    out.push_str("}\n");
                }
            }
        }
    }

    fn block(&self, node: usize, follows: Option<(&Vec<usize>, bool)>, out: &mut String) {
        let mut target = String::new();
        let mut within = false;
        for c in self.blocks[node].text.chars() {
            match c {
                GO | END if within => {
                    let to = self.places[&target.parse::<usize>().expect("an instruction")];
                    match follows {
                        Some((nodes, several)) if c == END && nodes.contains(&to) => {
                            if several {
                                let _ = write!(out, "at = {to};");
                            }
                        }
                        _ => out.push_str(&self.jumps[to]),
                    }
                    target.clear();
                    within = false;
                }
                GO | END => within = true,
                c if within => target.push(c),
                c => out.push(c),
            }
        }
    }

    // The region's loops and blocks, each after all that jump to it, in the order they were written where that leaves a choice
    fn order(&self, nodes: &[usize], inside: &BTreeSet<usize>, back: &BTreeSet<usize>, entries: &[usize]) -> Vec<Item> {
        let follows = |node: usize| self.next[node].iter().copied().filter(|to| inside.contains(to) && !back.contains(to));
        let groups = Self::groups(nodes, &follows);
        let mut group_of: HashMap<usize, usize> = HashMap::new();
        for (g, group) in groups.iter().enumerate() {
            for &node in group {
                group_of.insert(node, g);
            }
        }

        let mut entered: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); groups.len()];
        for &entry in entries {
            entered[group_of[&entry]].insert(entry);
        }
        let mut before = vec![0usize; groups.len()];
        for &node in nodes {
            for to in follows(node) {
                if group_of[&to] != group_of[&node] {
                    entered[group_of[&to]].insert(to);
                    before[group_of[&to]] += 1;
                }
            }
        }

        let first = |g: usize| *groups[g].iter().min().expect("a block");
        let mut ready: BinaryHeap<Reverse<(usize, usize)>> = (0..groups.len()).filter(|&g| before[g] == 0).map(|g| Reverse((first(g), g))).collect();
        let mut items = Vec::with_capacity(groups.len());
        while let Some(Reverse((_, g))) = ready.pop() {
            for &node in &groups[g] {
                for to in follows(node) {
                    let other = group_of[&to];
                    if other != g {
                        before[other] -= 1;
                        if before[other] == 0 {
                            ready.push(Reverse((first(other), other)));
                        }
                    }
                }
            }

            let loops = groups[g].len() > 1 || follows(groups[g][0]).any(|to| to == groups[g][0]);
            items.push(Item::Blocks { nodes: groups[g].clone(), entries: entered[g].iter().copied().collect(), loops });
        }

        items
    }

    // The blocks that can reach each other, together (Tarjan's, with a stack of its own)
    fn groups<I: Iterator<Item = usize>>(nodes: &[usize], follows: &impl Fn(usize) -> I) -> Vec<Vec<usize>> {
        let mut index: HashMap<usize, usize> = HashMap::new();
        let mut low: HashMap<usize, usize> = HashMap::new();
        let mut held: BTreeSet<usize> = BTreeSet::new();
        let mut stack: Vec<usize> = Vec::new();
        let mut groups = Vec::new();
        for &root in nodes {
            if index.contains_key(&root) {
                continue;
            }

            let mut visits: Vec<(usize, Vec<usize>)> = Vec::new();
            let mut enter = Some(root);
            loop {
                if let Some(node) = enter.take() {
                    let order = index.len();
                    index.insert(node, order);
                    low.insert(node, order);
                    stack.push(node);
                    held.insert(node);
                    visits.push((node, follows(node).collect()));
                }

                let Some((node, waiting)) = visits.last_mut() else { break };
                let node = *node;
                if let Some(to) = waiting.pop() {
                    if !index.contains_key(&to) {
                        enter = Some(to);
                    } else if held.contains(&to) {
                        low.insert(node, low[&node].min(index[&to]));
                    }
                    continue;
                }

                visits.pop();
                if let Some((parent, _)) = visits.last() {
                    low.insert(*parent, low[parent].min(low[&node]));
                }
                if low[&node] == index[&node] {
                    let mut group = Vec::new();
                    while let Some(member) = stack.pop() {
                        held.remove(&member);
                        group.push(member);
                        if member == node {
                            break;
                        }
                    }
                    group.sort_unstable();
                    groups.push(group);
                }
            }
        }

        groups
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Blocks numbered from 0, each ending as its text says: `>n` jumps to n, `?n` may, `.` returns
    fn laid(blocks: &[&str]) -> (String, bool) {
        let text = |block: &str| {
            let parts = block.split_whitespace().map(|part| match part.split_at(1) {
                (">", to) => format!("{END}{to}{END}"),
                ("?", to) => format!("if x {{ {GO}{to}{GO} }}"),
                _ => "return;".to_string(),
            });
            parts.map(|part| part + "\n").collect::<String>()
        };
        let blocks = blocks.iter().enumerate().map(|(at, block)| Block { at, text: format!("run({at});\n{}", text(block)) }).collect();
        let (text, dispatched) = Flow::write(blocks);
        (text.split_whitespace().collect::<Vec<_>>().join(" "), dispatched)
    }

    #[test]
    fn blocks_in_a_row_need_no_jump() {
        assert_eq!(laid(&[">1", ">2", "."]), ("run(0); run(1); run(2); return;".into(), false));
    }

    #[test]
    fn a_jump_past_something_leaves_a_block() {
        let expected = "'b2: { run(0); if x { break 'b2; } run(1); } run(2); return;";
        assert_eq!(laid(&["?2 >1", ">2", "."]), (expected.into(), false));
    }

    #[test]
    fn a_loop_goes_round_and_out() {
        let expected = "run(0); 'b3: { 'l1: loop { run(1); if x { break 'b3; } run(2); continue 'l1; } } run(3); return;";
        assert_eq!(laid(&[">1", "?3 >2", ">1", "."]), (expected.into(), false));
    }

    #[test]
    fn a_loop_in_a_loop_goes_round_either() {
        let expected = "'b3: { 'l0: loop { run(0); 'l1: loop { run(1); if x { continue 'l0; } if x { break 'b3; } run(2); continue 'l1; } } } run(3); return;";
        assert_eq!(laid(&[">1", "?0 ?3 >2", ">1", "."]), (expected.into(), false));
    }

    #[test]
    fn a_loop_entered_in_two_places_starts_by_choosing() {
        let expected = "'b1: { run(0); if x { at = 2; break 'b1; } at = 1; } \
            'l1: loop { 'b2: { 'b1: { match at { 1 => break 'b1, _ => break 'b2, } } run(1); } run(2); if x { at = 1; continue 'l1; } return; }";
        assert_eq!(laid(&["?2 >1", ">2", "?1 ."]), (expected.into(), true));
    }

    // A laid text run as Rust runs it: the blocks in order, `choose` saying which way each `if` goes
    struct Walk<'a> {
        parts: Vec<&'a str>,
        choices: u64,
        at: usize,
        ran: Vec<usize>,
    }

    fn choose(choices: &mut u64) -> bool {
        *choices = choices.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        *choices >> 40 & 1 == 1
    }

    impl Walk<'_> {
        // The place past the block that opens at `open`
        fn past(&self, open: usize) -> usize {
            let mut depth = 0;
            for (i, part) in self.parts.iter().enumerate().skip(open) {
                depth += i32::from(*part == "{") - i32::from(*part == "}");
                if depth == 0 {
                    return i + 1;
                }
            }
            self.parts.len()
        }

        // Runs from `i` to its block's end; the jump it left by (`'b3`, `'l1`, or `return`)
        fn run(&mut self, mut i: usize) -> Option<String> {
            while i < self.parts.len() && self.ran.len() < 200 {
                let part = self.parts[i];
                match part {
                    "}" => return None,
                    "return;" => return Some("return".into()),
                    "break" | "continue" => return Some(self.parts[i + 1].trim_end_matches(';').into()),
                    "at" => {
                        self.at = self.parts[i + 2].trim_end_matches(';').parse().unwrap();
                        i += 3;
                    }
                    "match" => {
                        let case = (i + 3..).step_by(4).find(|&k| self.parts[k] == "_" || self.parts[k] == self.at.to_string()).unwrap();
                        return Some(self.parts[case + 3].trim_end_matches(',').into());
                    }
                    "if" => {
                        if choose(&mut self.choices) {
                            return self.run(i + 3);
                        }
                        i = self.past(i + 2);
                    }
                    _ if part.starts_with("run(") => {
                        self.ran.push(part[4..part.len() - 2].parse().unwrap());
                        i += 1;
                    }
                    label => {
                        let label = label.trim_end_matches(':');
                        let loops = self.parts[i + 1] == "loop";
                        let open = i + 1 + usize::from(loops);
                        loop {
                            match self.run(open + 1) {
                                Some(to) if to == label && !loops => break,
                                Some(to) if to == label => {}
                                Some(to) => return Some(to),
                                None if loops => {}
                                None => break,
                            }
                            if self.ran.len() >= 200 {
                                return Some("return".into());
                            }
                        }
                        i = self.past(open);
                    }
                }
            }
            Some("return".into())
        }
    }

    #[test]
    fn any_jumps_at_all_run_what_they_say() {
        let mut random = 7u64;
        let mut next = |most: usize| {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (random >> 33) as usize % most
        };
        let mut dispatches = 0;
        for round in 0..2000 {
            let count = 2 + next(9);
            let jumps: Vec<(Vec<usize>, Option<usize>)> =
                (0..count).map(|_| ((0..next(3)).map(|_| next(count)).collect(), (next(6) > 0).then(|| next(count)))).collect();

            // As a method gives them: only what is reached from the first
            let mut reached = BTreeSet::new();
            let mut waiting = vec![0];
            while let Some(at) = waiting.pop() {
                if reached.insert(at) {
                    waiting.extend(jumps[at].0.iter().chain(&jumps[at].1));
                }
            }
            let place = |at: usize| reached.iter().position(|&one| one == at).unwrap();
            let blocks: Vec<String> = reached
                .iter()
                .map(|&at| {
                    let (some, last) = &jumps[at];
                    let mut text: Vec<String> = some.iter().map(|&to| format!("?{}", place(to))).collect();
                    text.push(last.map_or(".".into(), |to| format!(">{}", place(to))));
                    text.join(" ")
                })
                .collect();

            let (text, dispatched) = laid(&blocks.iter().map(String::as_str).collect::<Vec<_>>());
            dispatches += usize::from(dispatched);
            for seed in 0..8 {
                let mut walk = Walk { parts: text.split_whitespace().collect(), choices: round * 8 + seed, at: 0, ran: Vec::new() };
                walk.run(0);

                let (mut choices, mut ran, mut at) = (round * 8 + seed, Vec::new(), Some(0));
                while let Some(block) = at.filter(|_| ran.len() < 200) {
                    ran.push(block);
                    at = blocks[block].split_whitespace().find_map(|part| match part.split_at(1) {
                        ("?", to) => choose(&mut choices).then(|| Some(to.parse().unwrap())),
                        (">", to) => Some(Some(to.parse().unwrap())),
                        _ => Some(None),
                    }).unwrap();
                }
                assert_eq!(walk.ran, ran, "{blocks:?}\n{text}");
            }
        }
        assert!(dispatches > 100, "{dispatches} with a loop entered in several places");
    }
}

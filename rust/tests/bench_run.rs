//! Throwaway: runs each .asl named in ASL_BENCH (comma-separated) through the existing forge/run API.
//!
//! Each program runs ASL_BENCH_RUNS times (1 when unset) and prints its answer once, the fastest run's
//! time, what Forge's heap allocated in a run, its peak live bytes and the process's peak working set.
//! A program with a golden in the C# `Tests/golden/bench` (or `Tests/golden`) is checked against it.
mod support;
use support::*;

use asl::forge::forge_stats::ForgeStats;
use asl::memory_guard::MemoryGuard;

#[test]
fn bench_run() {
    let files = std::env::var("ASL_BENCH").unwrap_or_default();
    let runs: usize = std::env::var("ASL_BENCH_RUNS").ok().and_then(|r| r.parse().ok()).unwrap_or(1).max(1);
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || {
            let mut guard = MemoryGuard::new(MemoryGuard::DEFAULT_CEILING * 4, None, 5);
            for path in files.split(',').filter(|p| !p.is_empty()) {
                let source = std::fs::read_to_string(path).unwrap();
                let name = std::path::Path::new(path).file_name().unwrap().to_string_lossy().to_string();
                let stem = name.trim_end_matches(".asl").to_string();
                let golden = ["bench", "."]
                    .iter()
                    .map(|folder| cs::tests_dir().join("golden").join(folder).join(format!("{stem}.txt")))
                    .find(|p| p.exists())
                    .map(|p| std::fs::read_to_string(p).unwrap());
                let mut best = u128::MAX;
                let mut answer = None;
                let mut allocated = 0;
                for _ in 0..runs {
                    let script = forge(&source, options(&name, &[])).unwrap();
                    let before = ForgeStats::allocated_bytes();
                    let clock = std::time::Instant::now();
                    let got = run_plain(&script);
                    best = best.min(clock.elapsed().as_millis());
                    allocated = ForgeStats::allocated_bytes() - before;
                    script.dispose();
                    answer = Some(got);
                }

                let answer = answer.unwrap();
                let matches = match (&golden, &answer) {
                    (Some(g), Ok(Some(a))) => {
                        if g.replace("\r\n", "\n").trim_end() == a.trim_end() {
                            "golden ok"
                        } else {
                            "GOLDEN MISMATCH"
                        }
                    }
                    (Some(_), _) => "GOLDEN MISMATCH",
                    (None, _) => "no golden",
                };
                guard.check();
                println!(
                    "{name}: {:?}\n  {name} ms={best} forge_allocated_mb={:.1} forge_peak_live_mb={:.1} process_peak_mb={:.1} {matches}",
                    answer,
                    allocated as f64 / 1048576.0,
                    ForgeStats::peak_live_bytes() as f64 / 1048576.0,
                    guard.peak_megabytes()
                );
            }

            guard.dispose();
        })
        .unwrap()
        .join()
        .unwrap();
}

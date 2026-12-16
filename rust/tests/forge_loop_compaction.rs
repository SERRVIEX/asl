mod support;

use std::time::Duration;

use asl::forge::forge_listing::ForgeListing;
use asl::image::ASLX;
use asl::scripting::asl_exception::ASLLimit;
use asl::scripting::asl_options::ASLOptions;
use asl::scripting::asl_script::ASLScript;
use support::{cs::CsFile, fact};

#[test]
fn fused_loop_has_no_duplicate_branch_and_still_cancels() {
    fact("ASL.Tests.Unit.ForgeLoopCompactionTests.FusedLoopHasNoDuplicateBranchAndStillCancels", || {
        let cases = CsFile::load("Unit/ForgeLoopCompactionTests.cs");
        let bytes = ASLX::compile(cases.konst("Source"), None).map_err(|e| e.to_string())?.bytes;
        let mut options = ASLOptions::new();
        options.listings = true;
        options.time_limit = Duration::from_secs(2);
        let script = <dyn ASLScript>::load(&bytes, Some(options)).map_err(|e| e.to_string())?;
        let sum = script.function1::<i32, i32>("sum");
        for (n, expected) in [(4, 11), (5, 22), (3, 3)] {
            assert_eq!(sum(n).map_err(|e| e.message().to_owned())?, Some(expected));
        }

        let (_, listing) = ForgeListing::of(&*script).into_iter().find(|(name, _)| name.ends_with(".sum")).unwrap();
        let mut lines = listing.lines();
        let (_, branch) = lines.find_map(|line| line.split_once("  tick ")).unwrap();
        assert!(!lines.next().unwrap().ends_with(&format!("  {branch}")));

        // A bounded loop also terminates if a regression drops the back-edge check.
        let cancel = script.canceller();
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(25));
            cancel();
        });
        let stopped = sum(100_000_000);
        canceller.join().unwrap();
        assert_eq!(stopped.err().and_then(|e| e.limit()), Some(ASLLimit::Cancelled));
        assert_eq!(sum(4).map_err(|e| e.message().to_owned())?, Some(11));
        script.dispose();
        Ok(())
    });
}

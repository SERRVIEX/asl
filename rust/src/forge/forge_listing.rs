use crate::forge::forge_script::ForgeScript;
use crate::scripting::asl_script::ASLScript;

/// What Forge made of a script, for tools: each function's instructions, and what it could not lower.
pub struct ForgeListing;

impl ForgeListing {
    /// Every function lowered so far, with the instructions it was lowered to: each function's name and listing.
    pub fn of(script: &dyn ASLScript) -> Vec<(String, String)> {
        match script.as_any().downcast_ref::<ForgeScript>() {
            Some(forge) => forge.lowered().listings(),
            None => Vec::new(),
        }
    }

    /// Every function of the script lowered (none run): those that could not be, and why.
    pub fn failures(script: &dyn ASLScript) -> Vec<(String, String)> {
        let mut failures = Vec::new();
        if let Some(forge) = script.as_any().downcast_ref::<ForgeScript>() {
            for function in script.module().functions.iter() {
                let mut why = None;
                if forge.lowered().compile(function, &mut why).is_none() {
                    if let Some(why) = why {
                        failures.push((function.borrow().name().to_string(), why));
                    }
                }
            }
        }

        failures
    }
}

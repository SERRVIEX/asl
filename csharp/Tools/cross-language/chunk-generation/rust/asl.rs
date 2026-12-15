use asl::scripting::{asl_domains::ASLDomains, asl_options::ASLOptions, asl_script::ASLScript};
use chunks::{serve, Result, Workload};
use std::{env, fs, path::PathBuf, rc::Rc, sync::Arc, time::Duration};

struct ImageWorkload(Rc<dyn ASLScript>);

impl Workload for ImageWorkload {
    fn load() -> Result<Self> {
        let mut args = env::args_os().skip(1);
        let path = PathBuf::from(args.next().ok_or("expected an ASLX image path")?);
        if args.next().is_some() {
            return Err("expected one ASLX image path".into());
        }

        // Load and prepare the same image as the C# host before timing individual runs.
        let mut options = ASLOptions::new();
        options.file_name = path
            .with_extension("asl")
            .file_name()
            .ok_or("invalid image path")?
            .to_string_lossy()
            .into_owned();
        options.keep_bytecode = false;
        options.approved_domains = Some(Arc::new(ASLDomains::any()));
        options.memory_limit = 512 << 20;
        options.time_limit = Duration::from_secs(120);
        let script = <dyn ASLScript>::load(&fs::read(path)?, Some(options))?;
        script.prepare();
        Ok(Self(script))
    }

    fn run(&self) -> Result<String> {
        let result = self.0.run_until_settled(self.0.run(&[])?)?;
        result
            .as_ref()
            .and_then(|value| value.downcast_ref::<String>())
            .cloned()
            .ok_or_else(|| "expected a string from the chunk workload".into())
    }
}

impl Drop for ImageWorkload {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

fn main() -> Result<()> {
    serve::<ImageWorkload>()
}

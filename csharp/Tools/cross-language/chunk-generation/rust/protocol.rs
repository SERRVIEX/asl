//! The parent takes all measurements. Flush each response before waiting for the next command.

use std::io::{self, BufRead, Write};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub trait Workload: Sized {
    fn load() -> Result<Self>;
    fn run(&self) -> Result<String>;
}

pub fn serve<T: Workload>() -> Result<()> {
    let mut workload = None;
    let mut output = io::stdout().lock();
    writeln!(output, "READY")?;
    output.flush()?;

    for line in io::stdin().lock().lines() {
        match line?.as_str() {
            "load" => {
                if workload.is_some() {
                    return Err("already loaded".into());
                }
                workload = Some(T::load()?);
                writeln!(output, "LOADED")?;
            }
            "run" => {
                let result = workload.as_ref().ok_or("not loaded")?.run()?;
                writeln!(output, "RESULT")?;
                write!(output, "{result}")?;
                if !result.ends_with('\n') {
                    writeln!(output)?;
                }
                writeln!(output, "END")?;
            }
            "dispose" => {
                workload = None;
                writeln!(output, "DISPOSED")?;
            }
            "exit" => break,
            other => return Err(format!("unknown command: {other}").into()),
        }
        output.flush()?;
    }
    Ok(())
}

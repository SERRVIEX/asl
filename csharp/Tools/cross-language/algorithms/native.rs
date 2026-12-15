#[path = "../chunk-generation/rust/protocol.rs"]
mod protocol;

use protocol::{serve, Result, Workload};
use serde_json::{json, Value};
use std::{env, hint::black_box};

struct Algorithm {
    compute: fn(i32) -> i64,
    input: i32,
}

impl Workload for Algorithm {
    fn load() -> Result<Self> {
        let mut args = env::args().skip(1);
        let name = args.next().ok_or("expected one workload name")?;
        if args.next().is_some() {
            return Err("expected one workload name".into());
        }
        let (compute, input): (fn(i32) -> i64, i32) = match name.as_str() {
            "mandelbrot" => (mandelbrot, 320),
            "loop" => (arithmetic_loop, 1_000_000),
            "loop50m" => (long_loop, 50_000_000),
            "fib" => (|n| i64::from(fibonacci(n)), 27),
            "sieve" => (sieve, 200_000),
            "json" => (json_round_trip, 100_000),
            "strings" => (strings, 100_000),
            "list" => (list_sort, 1_000_000),
            _ => return Err(format!("unknown workload: {name}").into()),
        };
        Ok(Self { compute, input })
    }

    fn run(&self) -> Result<String> {
        let value = (self.compute)(black_box(self.input));
        Ok(value.to_string())
    }
}

fn mandelbrot(size: i32) -> i64 {
    let mut total = 0_i32;
    for py in 0..size {
        let y0 = py as f64 * 2.0 / size as f64 - 1.0;
        for px in 0..size {
            let x0 = px as f64 * 3.0 / size as f64 - 2.0;
            let mut x = 0.0;
            let mut y = 0.0;
            let mut step = 0;
            while step < 50 {
                let xx = x * x;
                let yy = y * y;
                if xx + yy > 4.0 {
                    break;
                }
                y = 2.0 * x * y + y0;
                x = xx - yy + x0;
                step += 1;
            }
            total += step;
        }
    }
    i64::from(total)
}

fn arithmetic_loop(iterations: i32) -> i64 {
    let mut a = 1_i32;
    let mut f = 0.0;
    for _ in 0..iterations {
        a = a.wrapping_mul(1664525).wrapping_add(1013904223) & 0x7fffffff;
        f = f + (a & 1023) as f64 * 0.5 - f * 0.001;
    }
    i64::from(a + (f * 1000.0 + 0.5).floor() as i32)
}

fn long_loop(iterations: i32) -> i64 {
    let mut a = 1_i64;
    let mut f = 0.0;
    for _ in 0..iterations {
        a = (a * 1103515245 + 12345) & 0x7fffffff;
        f = f + (a & 1023) as f64 * 0.5 - f * 0.001;
    }
    a + (f * 1000.0 + 0.5).floor() as i64
}

fn fibonacci(n: i32) -> i32 {
    if n <= 1 {
        return n;
    }
    fibonacci(n - 1) + fibonacci(n - 2)
}

fn sieve(limit: i32) -> i64 {
    let limit = limit as usize;
    let mut composite = vec![0_u8; limit + 1];
    let mut i = 2;
    while i * i <= limit {
        if composite[i] == 0 {
            let mut j = i * i;
            while j <= limit {
                composite[j] = 1;
                j += i;
            }
        }
        i += 1;
    }
    let mut count = 0;
    for i in 2..=limit {
        if composite[i] == 0 {
            count += 1;
        }
    }
    i64::from(count)
}

fn json_round_trip(iterations: i32) -> i64 {
    let mob = json!({
        "name": "zombie",
        "hp": 100,
        "speed": 3.5,
        "damage": 7.5,
        "hostile": true,
        "drops": ["bone", "flesh", "coin"],
        "spawn": {"minY": 0, "maxY": 64, "light": 7}
    });
    let mut total = 0;
    for _ in 0..iterations {
        let text = serde_json::to_string(&mob).expect("serialize mob");
        let back: Value = serde_json::from_str(&text).expect("parse mob");
        total += text.len() as i64
            + back["hp"].as_i64().expect("integer hp")
            + back["spawn"]["maxY"].as_i64().expect("integer maxY");
    }
    total
}

fn strings(iterations: i32) -> i64 {
    let mut total = 0;
    for i in 0..iterations {
        let a = String::from("mob") + &i.to_string() + ":" + &(i * 3).to_string() + "/" + "hp";
        let b = format!("mob {i} hp {} at {},{}", i % 100, i * 2, i * 7);
        total += a.len() + b.len();
    }
    total as i64
}

fn list_sort(count: i32) -> i64 {
    let mut list = Vec::new();
    let mut state = 12345_i64;
    for _ in 0..count {
        state = (state * 1103515245 + 12345) & 0x7fffffff;
        list.push((state % 1_000_000) as i32);
    }
    list.sort_unstable();
    let mut sum = 0;
    let mut previous = -1;
    for &value in &list {
        assert!(value >= previous, "list is not sorted");
        sum += i64::from(value);
        previous = value;
    }
    sum
}

fn main() -> Result<()> {
    serve::<Algorithm>()
}

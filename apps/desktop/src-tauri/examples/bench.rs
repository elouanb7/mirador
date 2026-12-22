//! The bench's server (`src/bench.rs`), started by `scripts/bench/run.mjs`.

fn main() {
    if let Err(error) = mirador_desktop_lib::bench::serve() {
        eprintln!("bench: {error}");
        std::process::exit(1);
    }
}

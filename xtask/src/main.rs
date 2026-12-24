mod bench;
mod decklink;
mod deps;
mod docs;
mod gen_media;
mod gen_samples;
mod ndi;
mod package;
mod package_macos;
mod package_windows;
mod test_long;

type Run = fn(&[String]) -> Result<(), String>;

const SUBCOMMANDS: &[(&str, &str, Run)] = &[
    (
        "deps",
        "Fetch or build the pinned FFmpeg and libmpv into target/deps",
        deps::run,
    ),
    (
        "gen-media",
        "Generate test media into target/test-media",
        gen_media::run,
    ),
    (
        "gen-samples",
        "Generate a codec sample matrix and MANIFEST.md (default target/samples)",
        gen_samples::run,
    ),
    ("test-long", "Run the long test group", test_long::run),
    (
        "bench",
        "Check the performance budgets from SPEC.md",
        bench::run,
    ),
    (
        "docs",
        "Build the offline documentation into target/site/offline (needs Node)",
        docs::run,
    ),
    (
        "decklink-helper",
        "Build the DeckLink helper when DECKLINK_SDK_DIR is set",
        decklink::run,
    ),
    (
        "ndi-helper",
        "Build the NDI helper when NDI_SDK_DIR is set",
        ndi::run,
    ),
    (
        "package",
        "Build the .app on macOS or the zip on Windows",
        package::run,
    ),
];

fn usage() -> String {
    let mut out = String::from("Usage: cargo xtask <SUBCOMMAND> [ARGS]\n\nSubcommands:\n");
    for (name, help, _) in SUBCOMMANDS {
        out.push_str(&format!("  {name:<16} {help}\n"));
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None | Some("--help" | "-h" | "help") => {
            print!("{}", usage());
            0
        }
        Some(name) => match SUBCOMMANDS.iter().find(|(n, _, _)| *n == name) {
            Some((_, _, run)) => match run(&args[1..]) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("xtask {name}: {e}");
                    1
                }
            },
            None => {
                eprint!("unknown subcommand: {name}\n\n{}", usage());
                2
            }
        },
    };
    std::process::exit(code);
}

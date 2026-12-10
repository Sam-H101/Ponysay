//! ponysay — cowsay for ponies.

mod ansi;
mod balloon;
mod pony;
mod store;
mod term;
mod width;
mod wrap;

use std::env;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use ansi::ColorMode;
use balloon::Balloon;
use pony::{Pony, Speech};
use store::Store;
use term::Rng;

const HELP: &str = "\
ponysay — cowsay for ponies

Usage: ponysay [OPTIONS] [MESSAGE]...
       ponythink [OPTIONS] [MESSAGE]...

With no MESSAGE, the message is read from standard input.

Options:
  -f, --pony <NAME|FILE>    Pony to use; repeat to pick one of several at random
  -q, --quote               Let the pony say one of its own quotes
  -b, --balloon <STYLE>     Balloon style (default: rounded); see --list-balloons
  -t, --think               Thought bubble instead of speech balloon
  -W, --wrap <COLS|none>    Column to wrap the message at (default: terminal width)
  -o, --pony-only           Print just the pony, no balloon
  -x, --extras              Include the extra ponies in random selection and --list
  -i, --info                Show the pony's metadata instead of a message
  -l, --list                List available ponies
  -B, --list-balloons       List available balloon styles
      --color <WHEN>        auto, 256, truecolor or never (default: auto)
  -h, --help                Show this help
  -V, --version             Show the version

Environment:
  PONYSAY_DATA   Directory containing ponies/, balloons/ and ponyquotes/
  NO_COLOR       Disable colour unless --color says otherwise
";

#[derive(Default)]
struct Args {
    ponies: Vec<String>,
    quote: bool,
    balloon: Option<String>,
    think: bool,
    wrap: Option<String>,
    pony_only: bool,
    extras: bool,
    info: bool,
    list: bool,
    list_balloons: bool,
    color: Option<String>,
    help: bool,
    version: bool,
    message: Vec<String>,
}

fn parse_args(argv: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut args = Args::default();
    let mut argv = argv.peekable();
    let mut positional_only = false;

    while let Some(arg) = argv.next() {
        if positional_only || arg == "-" || !arg.starts_with('-') {
            args.message.push(arg);
            continue;
        }
        if arg == "--" {
            positional_only = true;
            continue;
        }
        // Normalise to (flag, optional inline value).
        let mut flags: Vec<(String, Option<String>)> = Vec::new();
        if let Some(long) = arg.strip_prefix("--") {
            match long.split_once('=') {
                Some((k, v)) => flags.push((format!("--{k}"), Some(v.to_string()))),
                None => flags.push((arg.clone(), None)),
            }
        } else {
            let shorts: Vec<char> = arg[1..].chars().collect();
            for (n, c) in shorts.iter().enumerate() {
                if "fbW".contains(*c) && n + 1 < shorts.len() {
                    flags.push((format!("-{c}"), Some(shorts[n + 1..].iter().collect())));
                    break;
                }
                flags.push((format!("-{c}"), None));
            }
        }
        for (flag, inline) in flags {
            let mut value = |name: &str| {
                inline.clone().or_else(|| argv.next()).ok_or_else(|| format!("{name} needs a value"))
            };
            match flag.as_str() {
                "-f" | "--pony" => args.ponies.push(value("--pony")?),
                "-b" | "--balloon" => args.balloon = Some(value("--balloon")?),
                "-W" | "--wrap" => args.wrap = Some(value("--wrap")?),
                "--color" | "--colour" => args.color = Some(value("--color")?),
                "-q" | "--quote" => args.quote = true,
                "-t" | "--think" => args.think = true,
                "-o" | "--pony-only" => args.pony_only = true,
                "-x" | "--extras" => args.extras = true,
                "-i" | "--info" => args.info = true,
                "-l" | "--list" => args.list = true,
                "-B" | "--list-balloons" => args.list_balloons = true,
                "-h" | "--help" => args.help = true,
                "-V" | "--version" => args.version = true,
                other => return Err(format!("unknown option {other} (try --help)")),
            }
        }
    }
    Ok(args)
}

/// Strip the common left padding and trailing blanks that `fortune` adds.
fn tidy_message(raw: &str) -> String {
    let lines: Vec<&str> = raw.trim_end_matches(['\n', '\r']).lines().collect();
    let pad = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(pad..).unwrap_or("").trim_end_matches(' '))
        .collect::<Vec<_>>()
        .join("\n")
}

fn print_columns(out: &mut impl Write, names: &[String]) -> io::Result<()> {
    if !io::stdout().is_terminal() {
        for n in names {
            writeln!(out, "{n}")?;
        }
        return Ok(());
    }
    let width = term::width().unwrap_or(80);
    let col = names.iter().map(|n| width::str_width(n)).max().unwrap_or(0) + 2;
    let per_row = (width / col).max(1);
    let rows = names.len().div_ceil(per_row);
    for r in 0..rows {
        let mut line = String::new();
        for c in 0..per_row {
            if let Some(name) = names.get(c * rows + r) {
                line.push_str(name);
                line.push_str(&" ".repeat(col - width::str_width(name)));
            }
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    Ok(())
}

fn load_balloon(store: &Store, name: Option<&str>, think: bool) -> Result<Balloon, String> {
    let name = name.unwrap_or("rounded");
    if let Some(b) = Balloon::builtin(name, think) {
        return Ok(b);
    }
    let path = store.find_balloon(name, think).ok_or_else(|| {
        let kind = if think { "think" } else { "say" };
        format!("no {kind} balloon named {name:?} (see --list-balloons)")
    })?;
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    Balloon::parse(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn run() -> Result<(), String> {
    let mut argv = env::args();
    let invoked_as = argv.next().unwrap_or_default();
    let mut args = parse_args(argv)?;
    // file_stem, so that ponythink.exe counts too.
    if Path::new(&invoked_as).file_stem().is_some_and(|n| n.eq_ignore_ascii_case("ponythink")) {
        args.think = true;
    }

    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let io_err = |e: io::Error| e.to_string();

    if args.help {
        return out.write_all(HELP.as_bytes()).map_err(io_err);
    }
    if args.version {
        return writeln!(out, "ponysay {}", env!("CARGO_PKG_VERSION")).map_err(io_err);
    }

    let store = Store::locate()?;
    if args.list {
        return print_columns(&mut out, &store.ponies(args.extras, true)).map_err(io_err);
    }
    if args.list_balloons {
        let mut names: Vec<String> = balloon::BUILTIN.iter().map(|s| s.to_string()).collect();
        names.extend(store.balloons());
        return print_columns(&mut out, &names).map_err(io_err);
    }

    let ansi_ok = term::prepare();
    let color = match args.color.as_deref() {
        None | Some("auto") if !ansi_ok => ColorMode::None,
        None | Some("auto") => term::auto_color(),
        Some("256" | "always") => ColorMode::Indexed,
        Some("truecolor" | "24bit") => ColorMode::TrueColor,
        Some("never" | "none") => ColorMode::None,
        Some(other) => return Err(format!("--color takes auto, 256, truecolor or never, not {other:?}")),
    };
    let term_width = term::width();
    let wrap_at = match args.wrap.as_deref() {
        None => Some(term_width.unwrap_or(80)),
        Some("none" | "n" | "0") => None,
        Some(v) => Some(v.parse::<usize>().map_err(|_| format!("--wrap takes a number or 'none', not {v:?}"))?),
    };

    // Choose the pony.
    let mut rng = Rng::new();
    for name in &args.ponies {
        if store.find_pony(name).is_none() {
            let known = store.ponies(true, true);
            let hint = store::suggest(name, &known).map(|s| format!(" — did you mean {s:?}?")).unwrap_or_default();
            return Err(format!("no pony named {name:?}{hint}"));
        }
    }
    let mut pool = if !args.ponies.is_empty() {
        args.ponies.clone()
    } else if args.quote {
        store.quoted_ponies()
    } else {
        store.ponies(args.extras, false)
    };
    if args.quote {
        pool.retain(|p| !store.quotes(p).is_empty());
        if pool.is_empty() {
            return Err("none of the chosen ponies have any quotes".into());
        }
    }
    let name = rng.pick(&pool).ok_or("no ponies found in the data directory")?.clone();
    let path = store.find_pony(&name).ok_or_else(|| format!("no pony named {name:?}"))?;
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let pony = Pony::parse(&String::from_utf8_lossy(&bytes));

    // Choose the message.
    let rows = if args.pony_only {
        pony.render(None)
    } else {
        let message = if args.info {
            let mut lines: Vec<String> =
                pony.meta.iter().map(|(k, v)| format!("\x1b[1m{k}\x1b[22m: {v}")).collect();
            lines.extend(pony.comment.iter().cloned());
            lines.join("\n").trim_end().to_string()
        } else if args.quote {
            let quotes = store.quotes(&name);
            let file = rng.pick(&quotes).expect("pool was filtered to ponies with quotes");
            fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?
        } else if !args.message.is_empty() {
            args.message.join(" ")
        } else {
            let mut buf = Vec::new();
            io::stdin().lock().read_to_end(&mut buf).map_err(io_err)?;
            String::from_utf8_lossy(&buf).into_owned()
        };
        let message = tidy_message(&message);
        let balloon = load_balloon(&store, args.balloon.as_deref(), args.think)?;
        pony.render(Some(&Speech { balloon: &balloon, message: &message, wrap_at }))
    };

    // Art wider than the terminal would wrap into garbage, so clip it there.
    let clip = if io::stdout().is_terminal() { term_width } else { None };
    out.write_all(ansi::emit(&rows, color, clip).as_bytes())
        .and_then(|_| out.flush())
        .map_err(io_err)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        // A closed pipe (`ponysay -l | head`) is not an error worth reporting.
        Err(e) if e.contains("Broken pipe") => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ponysay: {e}");
            ExitCode::FAILURE
        }
    }
}

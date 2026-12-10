//! End-to-end checks against the real pony data in this repository.

use std::process::{Command, Output};

fn ponysay(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ponysay"))
        .args(args)
        .env("PONYSAY_DATA", env!("CARGO_MANIFEST_DIR"))
        .env_remove("NO_COLOR")
        .env_remove("COLORTERM")
        .output()
        .expect("ponysay runs")
}

fn stdout(args: &[&str]) -> String {
    let out = ponysay(args);
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn every_pony_renders_with_and_without_a_balloon() {
    let names = stdout(&["--list", "--extras"]);
    assert!(names.lines().count() > 400);
    for name in names.lines() {
        let said = stdout(&["-f", name, "--color", "never", "-W", "none", "hello there"]);
        assert!(said.contains("hello there"), "{name} lost its message");
        assert!(!said.contains('\u{1b}'), "{name} leaked an escape with --color never");
        assert!(!said.contains("$balloon"), "{name} left a directive in the output");
        assert!(!stdout(&["-f", name, "-o"]).is_empty());
    }
}

#[test]
fn every_balloon_style_loads() {
    for style in stdout(&["--list-balloons"]).lines() {
        stdout(&["-f", "applejack", "-b", style, "x"]);
        stdout(&["-f", "applejack", "-b", style, "--think", "x"]);
    }
}

#[test]
fn message_wraps_inside_the_requested_width() {
    let text = "word ".repeat(60);
    let out = stdout(&["-f", "applejack", "-b", "ascii", "-W", "50", "--color", "never", &text]);
    let balloon: Vec<&str> = out.lines().take_while(|l| !l.trim_start().starts_with('-')).collect();
    assert!(balloon.len() > 3);
    assert!(balloon.iter().all(|l| l.chars().count() <= 50), "{out}");
}

#[test]
fn colour_modes() {
    assert!(stdout(&["-f", "applejack", "--color", "256", "x"]).contains("\u{1b}[38;5;"));
    assert!(stdout(&["-f", "applejack", "--color", "truecolor", "x"]).contains("\u{1b}[38;2;"));
}

#[test]
fn quotes_and_errors() {
    assert!(!stdout(&["-q", "-f", "applejack", "--color", "never"]).is_empty());
    assert!(!stdout(&["-q"]).is_empty());
    let out = ponysay(&["-f", "aplejack", "x"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("applejack"));
}

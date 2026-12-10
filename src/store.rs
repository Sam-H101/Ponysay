//! Locating ponies, balloons and quotes on disk.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub struct Store {
    pub root: PathBuf,
}

fn looks_like_data(dir: &Path) -> bool {
    dir.join("ponies").is_dir()
}

/// Alternative pony names are symlinks. Where git cannot make symlinks
/// (`core.symlinks=false`, the Windows default) it writes a small file
/// holding the target path instead, such as `./sparkler.pony`. Returns
/// that target if `path` is such a file.
fn link_stub_target(path: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 255 {
        return None;
    }
    let text = fs::read_to_string(path).ok()?;
    let target = text.trim();
    if target.is_empty() || target.contains(['\n', '\r']) || !target.ends_with(".pony") {
        return None;
    }
    let resolved = path.parent()?.join(target);
    resolved.is_file().then_some(resolved)
}

/// Follow link stubs (up to a few hops) to the real pony file.
fn resolve_pony(mut path: PathBuf) -> PathBuf {
    for _ in 0..8 {
        match link_stub_target(&path) {
            Some(next) => path = next,
            None => break,
        }
    }
    path
}

fn is_alias(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) || link_stub_target(path).is_some()
}

/// Where per-user data lives when not next to the executable.
fn user_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    match (env::var_os("XDG_DATA_HOME"), env::var_os("HOME")) {
        (Some(x), _) if !x.is_empty() => dirs.push(Path::new(&x).join("ponysay")),
        (_, Some(h)) => dirs.push(Path::new(&h).join(".local/share/ponysay")),
        _ => {}
    }
    if cfg!(windows) {
        for var in ["LOCALAPPDATA", "APPDATA"] {
            if let Some(d) = env::var_os(var).filter(|d| !d.is_empty()) {
                dirs.push(Path::new(&d).join("ponysay"));
            }
        }
    } else {
        let xdg = env::var("XDG_DATA_DIRS").unwrap_or_default();
        let xdg = if xdg.is_empty() { "/usr/local/share:/usr/share".to_string() } else { xdg };
        dirs.extend(xdg.split(':').map(|d| Path::new(d).join("ponysay")));
    }
    dirs
}

impl Store {
    /// Find the data directory: `$PONYSAY_DATA`, next to the executable
    /// (installed or in a cargo target dir), the XDG data dirs (on Windows,
    /// `%LOCALAPPDATA%` and `%APPDATA%`), then the source tree this binary
    /// was built from.
    pub fn locate() -> Result<Store, String> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(p) = env::var_os("PONYSAY_DATA") {
            candidates.push(p.into());
        }
        if let Ok(exe) = env::current_exe().and_then(fs::canonicalize) {
            let mut dir = exe.parent();
            if let Some(d) = dir {
                candidates.push(d.join("../share/ponysay"));
            }
            for _ in 0..4 {
                let Some(d) = dir else { break };
                candidates.push(d.to_path_buf());
                dir = d.parent();
            }
        }
        candidates.extend(user_data_dirs());
        candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

        candidates
            .into_iter()
            .find(|c| looks_like_data(c))
            .map(|root| Store { root })
            .ok_or_else(|| "cannot find pony data; set PONYSAY_DATA to a directory containing ponies/".into())
    }

    fn pony_dirs(&self, extras: bool) -> Vec<PathBuf> {
        let mut dirs = vec![self.root.join("ponies")];
        if extras {
            dirs.push(self.root.join("extraponies"));
        }
        dirs
    }

    /// Pony names. With `aliases` false, symlinked alternative names are left out.
    pub fn ponies(&self, extras: bool, aliases: bool) -> Vec<String> {
        let mut names = BTreeSet::new();
        for dir in self.pony_dirs(extras) {
            let Ok(entries) = fs::read_dir(dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "pony") && (aliases || !is_alias(&path)) {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        names.insert(stem.to_string());
                    }
                }
            }
        }
        names.into_iter().collect()
    }

    /// Resolve a pony given by name or by path.
    pub fn find_pony(&self, name: &str) -> Option<PathBuf> {
        if name.contains('/') || name.ends_with(".pony") {
            let p = PathBuf::from(name);
            return p.is_file().then(|| resolve_pony(p));
        }
        self.pony_dirs(true)
            .into_iter()
            .map(|d| d.join(format!("{name}.pony")))
            .find(|p| p.is_file())
            .map(resolve_pony)
    }

    pub fn balloons(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(self.root.join("balloons")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e == "say") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        names.insert(stem.to_string());
                    }
                }
            }
        }
        names.into_iter().collect()
    }

    pub fn find_balloon(&self, name: &str, think: bool) -> Option<PathBuf> {
        if name.contains('/') {
            let p = PathBuf::from(name);
            return p.is_file().then_some(p);
        }
        // Styles without a dedicated thought bubble fall back to the speech one.
        let exts: &[&str] = if think { &["think", "say"] } else { &["say"] };
        exts.iter()
            .map(|ext| self.root.join("balloons").join(format!("{name}.{ext}")))
            .find(|p| p.is_file())
    }

    /// Quote files usable by `pony`. `ponyquotes/ponies` lists groups of
    /// ponies (`a+b+c`) that share quotes; quote files are `<member>.<n>`.
    pub fn quotes(&self, pony: &str) -> Vec<PathBuf> {
        let dir = self.root.join("ponyquotes");
        let groups = fs::read_to_string(dir.join("ponies")).unwrap_or_default();
        let group: Vec<&str> = groups
            .lines()
            .map(|l| l.split('+').collect::<Vec<_>>())
            .find(|g| g.contains(&pony))
            .unwrap_or_else(|| vec![pony]);
        let mut files = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if let Some((stem, n)) = name.rsplit_once('.') {
                    if group.contains(&stem) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
                        files.push(entry.path());
                    }
                }
            }
        }
        files.sort();
        files
    }

    /// Every pony name that has at least one quote.
    pub fn quoted_ponies(&self) -> Vec<String> {
        let dir = self.root.join("ponyquotes");
        let mut stems = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if let Some((stem, _)) = entry.file_name().to_str().and_then(|n| n.rsplit_once('.')) {
                    stems.insert(stem.to_string());
                }
            }
        }
        let groups = fs::read_to_string(dir.join("ponies")).unwrap_or_default();
        let mut out = BTreeSet::new();
        for line in groups.lines() {
            let members: Vec<&str> = line.split('+').collect();
            if members.iter().any(|m| stems.contains(*m)) {
                out.extend(members.iter().map(|m| m.to_string()));
            }
        }
        out.into_iter().filter(|p| self.find_pony(p).is_some()).collect()
    }
}

/// Closest known name to a misspelt one, if it is close enough to suggest.
pub fn suggest<'a>(wanted: &str, known: &'a [String]) -> Option<&'a str> {
    let wanted: Vec<char> = wanted.to_lowercase().chars().collect();
    known
        .iter()
        .map(|k| (edit_distance(&wanted, &k.chars().collect::<Vec<_>>()), k))
        .filter(|(d, _)| *d <= (wanted.len() / 3).max(1))
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k.as_str())
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push((prev[j] + usize::from(ca != cb)).min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_stubs_resolve_to_their_target() {
        let dir = env::temp_dir().join(format!("ponysay-stub-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("ponies")).unwrap();
        fs::write(dir.join("ponies/real.pony"), "$$$\nNAME: Real\n$$$\n art\n").unwrap();
        fs::write(dir.join("ponies/alias.pony"), "./real.pony").unwrap();
        fs::write(dir.join("ponies/alias2.pony"), "alias.pony").unwrap();
        let store = Store { root: dir.clone() };

        assert_eq!(store.find_pony("alias2"), Some(dir.join("ponies/./real.pony")));
        assert_eq!(store.ponies(false, true), ["alias", "alias2", "real"]);
        assert_eq!(store.ponies(false, false), ["real"]);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn suggestions() {
        let known = vec!["applejack".to_string(), "rarity".to_string()];
        assert_eq!(suggest("aplejack", &known), Some("applejack"));
        assert_eq!(suggest("zzzzzz", &known), None);
    }
}

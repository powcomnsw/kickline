//! Which build this is, for the window's title and for every recording: two
//! installers of the same version are otherwise impossible to tell apart.
//!
//! `KICKLINE_BUILD` reads "742 · parts2 · df1e037": the number of commits
//! behind it (it only ever rises, and is the same on Mac and Windows), the
//! branch, and the commit.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let s = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !s.is_empty()).then_some(s)
}

fn main() {
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let commit = git(&["rev-parse", "--short=7", "HEAD"]).or_else(|| env("GITHUB_SHA").map(|s| s.chars().take(7).collect()));
    // (On GitHub the checkout has no branch: its name is in the environment.)
    let branch = env("GITHUB_REF_NAME").or_else(|| git(&["rev-parse", "--abbrev-ref", "HEAD"]).filter(|b| b != "HEAD"));
    // (A shallow checkout would count one commit: no number is better than a wrong one.)
    let shallow = git(&["rev-parse", "--is-shallow-repository"]).is_some_and(|s| s == "true");
    let number = git(&["rev-list", "--count", "HEAD"]).filter(|_| !shallow);
    let parts: Vec<String> = [number, branch, commit].into_iter().flatten().collect();
    println!("cargo:rustc-env=KICKLINE_BUILD={}", if parts.is_empty() { "unknown".to_string() } else { parts.join(" · ") });
    for k in ["GITHUB_SHA", "GITHUB_REF_NAME"] {
        println!("cargo:rerun-if-env-changed={k}");
    }
    // A new commit or another branch is another build.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={dir}/HEAD");
        println!("cargo:rerun-if-changed={dir}/logs/HEAD");
    }
}

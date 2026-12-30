//! Which Kickline this is.

/// Which build this is: "742 · parts2 · df1e037" (see build.rs).
pub const BUILD: &str = env!("KICKLINE_BUILD");

/// The version and the build, as shown: "0.14.3 (build 742 · parts2 · df1e037)".
pub fn version_and_build() -> String {
    format!("{} (build {BUILD})", env!("CARGO_PKG_VERSION"))
}

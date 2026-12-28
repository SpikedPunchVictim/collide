//! Project ecosystems and the opt-in build caches offered for them (ts-0623-ec).
//!
//! Marker matching and environment variables only, with no filesystem I/O: `host` feeds it the top-level names of a
//! repository and says which accelerators are on the PATH. Every cache is a folder of the board's own toolchain cache,
//! so it is never shared between boards, `workspace.disk` sizes it and `workspace.clear` deletes it. Nothing is ever
//! installed.

use std::path::Path;

/// The accelerators looked for on the PATH.
pub const ACCELERATORS: [&str; 2] = ["ccache", "sccache"];

/// An ecosystem and the top-level file names that show it. A name starting with `*` matches an ending.
const ECOSYSTEMS: [(&str, &[&str]); 6] = [
    ("Rust", &["Cargo.toml"]),
    ("TypeScript/JavaScript", &["package.json"]),
    ("Go", &["go.mod", "go.work"]),
    ("C/C++", &["CMakeLists.txt", "meson.build", "configure.ac"]),
    (
        "C#/F#",
        &["*.sln", "*.slnx", "*.csproj", "*.fsproj", "global.json"],
    ),
    (
        "Java/Kotlin",
        &[
            "pom.xml",
            "build.gradle",
            "build.gradle.kts",
            "settings.gradle",
            "settings.gradle.kts",
        ],
    ),
];

/// One cache that can be turned on.
pub struct CacheKind {
    pub id: &'static str,
    pub ecosystem: &'static str,
    pub title: &'static str,
    pub detail: &'static str,
    /// The program that must be on the PATH.
    pub tool: Option<&'static str>,
    /// Why it cannot be turned on even with its program there.
    pub unsupported: Option<&'static str>,
    /// Each variable and the folder of the board's cache it names.
    folders: &'static [(&'static str, &'static str)],
}

pub const CACHES: [CacheKind; 6] = [
    CacheKind {
        id: "sccache",
        ecosystem: "Rust",
        title: "sccache compiler cache",
        detail: "Reuses compiled Rust crates between runs.",
        tool: Some("sccache"),
        unsupported: Some(
            "not offered yet: its background server does not fit a run's sandbox and may be shared with your own",
        ),
        folders: &[],
    },
    CacheKind {
        id: "npm",
        ecosystem: "TypeScript/JavaScript",
        title: "npm and Yarn download cache",
        detail: "Keeps downloaded packages between runs. It starts empty.",
        tool: None,
        unsupported: None,
        folders: &[("npm_config_cache", "npm"), ("YARN_CACHE_FOLDER", "yarn")],
    },
    CacheKind {
        id: "go",
        ecosystem: "Go",
        title: "Go build and module caches",
        detail: "Keeps builds and modules between runs. It starts empty, so modules are downloaded again.",
        tool: None,
        unsupported: None,
        folders: &[("GOCACHE", "go-build"), ("GOMODCACHE", "go-mod")],
    },
    CacheKind {
        id: "ccache",
        ecosystem: "C/C++",
        title: "ccache compiler cache",
        detail: "Reuses compiled C and C++ objects in CMake builds.",
        tool: Some("ccache"),
        unsupported: None,
        folders: &[("CCACHE_DIR", "ccache")],
    },
    CacheKind {
        id: "nuget",
        ecosystem: "C#/F#",
        title: "NuGet package cache",
        detail: "Keeps restored packages between runs. It starts empty.",
        tool: None,
        unsupported: None,
        folders: &[("NUGET_PACKAGES", "nuget")],
    },
    CacheKind {
        id: "gradle",
        ecosystem: "Java/Kotlin",
        title: "Gradle cache",
        detail: "Keeps Gradle's downloads and build cache between runs. It starts empty.",
        tool: None,
        unsupported: None,
        folders: &[("GRADLE_USER_HOME", "gradle")],
    },
];

/// The ecosystems shown by a repository's top-level names.
pub fn detect(names: &[String]) -> Vec<&'static str> {
    let shows = |marker: &str| match marker.strip_prefix('*') {
        Some(ending) => names.iter().any(|name| name.ends_with(ending)),
        None => names.iter().any(|name| name == marker),
    };
    ECOSYSTEMS
        .iter()
        .filter(|(_, markers)| markers.iter().any(|marker| shows(marker)))
        .map(|(ecosystem, _)| *ecosystem)
        .collect()
}

/// The variables that the caches named in `enabled` set, with their folders under `cache`. `tool` gives where a
/// program is; a cache whose program is gone, and an id that is not known or not supported, sets nothing.
pub fn environment(
    enabled: &[String],
    cache: &Path,
    tool: impl Fn(&str) -> Option<String>,
) -> Vec<(&'static str, String)> {
    let mut env = Vec::new();
    for kind in CACHES.iter().filter(|kind| kind.unsupported.is_none()) {
        if !enabled.iter().any(|id| id == kind.id) {
            continue;
        }
        let program = match kind.tool {
            Some(name) => match tool(name) {
                Some(path) => Some(path),
                None => continue,
            },
            None => None,
        };
        env.extend(kind.folders.iter().map(|(variable, folder)| {
            (*variable, cache.join(folder).to_string_lossy().into_owned())
        }));
        if kind.id == "go" {
            // Keep downloaded modules writable so Clear cache can delete them (ts-0623-ec r1-A-1).
            env.push(("GOFLAGS", "-modcacherw".to_string()));
        }
        if let Some(program) = program {
            env.push(("CMAKE_C_COMPILER_LAUNCHER", program.clone()));
            env.push(("CMAKE_CXX_COMPILER_LAUNCHER", program));
        }
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn each_ecosystem_is_detected_by_its_markers() {
        let names = owned(&[
            "Cargo.toml",
            "package.json",
            "go.mod",
            "CMakeLists.txt",
            "App.fsproj",
            "pom.xml",
        ]);
        assert_eq!(detect(&names).len(), ECOSYSTEMS.len());
        assert!(detect(&owned(&["README.md", "Makefile"])).is_empty());
    }

    #[test]
    fn only_enabled_caches_with_their_program_set_variables() {
        let cache = Path::new("/c");
        let enabled = owned(&["go", "ccache", "sccache", "unknown"]);
        let without = environment(&enabled, cache, |_| None);
        assert_eq!(
            without,
            [
                ("GOCACHE", "/c/go-build".to_string()),
                ("GOMODCACHE", "/c/go-mod".to_string()),
                ("GOFLAGS", "-modcacherw".to_string()),
            ]
        );
        let with = environment(&enabled, cache, |name| Some(format!("/bin/{name}")));
        assert!(with.contains(&("CCACHE_DIR", "/c/ccache".to_string())));
        assert!(with.contains(&("CMAKE_C_COMPILER_LAUNCHER", "/bin/ccache".to_string())));
        assert!(!with.iter().any(|(name, _)| *name == "RUSTC_WRAPPER"));
        assert!(environment(&[], cache, |_| None).is_empty());
    }
}

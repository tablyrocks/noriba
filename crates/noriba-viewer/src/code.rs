//! Source-file view (v0.5.13 spec §2.2): which highlight.js language a file
//! gets, when highlighting is allowed and when a file is not text.

use std::path::Path;

/// A highlight.js language id plus the name the header shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub id: &'static str,
    pub name: &'static str,
}

/// Shown without highlighting.
pub const PLAIN: Language = Language {
    id: "plaintext",
    name: "Text",
};

/// Files larger than this are shown as plain text (no highlighting).
pub const MAX_HIGHLIGHT_BYTES: usize = 512 * 1024;

/// How many leading bytes `looks_binary` inspects.
const BINARY_SNIFF_BYTES: usize = 8 * 1024;

const fn lang(id: &'static str, name: &'static str) -> Language {
    Language { id, name }
}

const RUST: Language = lang("rust", "Rust");
const PYTHON: Language = lang("python", "Python");
const JAVASCRIPT: Language = lang("javascript", "JavaScript");
const TYPESCRIPT: Language = lang("typescript", "TypeScript");
const C: Language = lang("c", "C");
const CPP: Language = lang("cpp", "C++");
const CSHARP: Language = lang("csharp", "C#");
const GO: Language = lang("go", "Go");
const JAVA: Language = lang("java", "Java");
const KOTLIN: Language = lang("kotlin", "Kotlin");
const SWIFT: Language = lang("swift", "Swift");
const OBJC: Language = lang("objectivec", "Objective-C");
const BASH: Language = lang("bash", "Bash");
const JSON: Language = lang("json", "JSON");
const YAML: Language = lang("yaml", "YAML");
const TOML: Language = lang("ini", "TOML");
const INI: Language = lang("ini", "INI");
const XML: Language = lang("xml", "HTML, XML");
const CSS: Language = lang("css", "CSS");
const SCSS: Language = lang("scss", "SCSS");
const LESS: Language = lang("less", "Less");
const SQL: Language = lang("sql", "SQL");
const DIFF: Language = lang("diff", "Diff");
const MAKEFILE: Language = lang("makefile", "Makefile");
const LUA: Language = lang("lua", "Lua");
const PERL: Language = lang("perl", "Perl");
const PHP: Language = lang("php", "PHP");
const RUBY: Language = lang("ruby", "Ruby");
const R: Language = lang("r", "R");
const GRAPHQL: Language = lang("graphql", "GraphQL");
const WASM: Language = lang("wasm", "WebAssembly");
const VBNET: Language = lang("vbnet", "Visual Basic .NET");

/// Every distinct id the table can hand to the page.
#[cfg(test)]
pub(crate) const ALL_IDS: &[&str] = &[
    "rust",
    "python",
    "javascript",
    "typescript",
    "c",
    "cpp",
    "csharp",
    "go",
    "java",
    "kotlin",
    "swift",
    "objectivec",
    "bash",
    "json",
    "yaml",
    "ini",
    "xml",
    "css",
    "scss",
    "less",
    "sql",
    "diff",
    "makefile",
    "lua",
    "perl",
    "php",
    "ruby",
    "r",
    "graphql",
    "wasm",
    "vbnet",
];

/// Whole file names that decide the language (matched case-insensitively).
const BY_NAME: &[(&str, Language)] = &[
    ("Makefile", MAKEFILE),
    ("GNUmakefile", MAKEFILE),
    ("makefile", MAKEFILE),
];

/// Lowercase extension to language.
const TABLE: &[(&str, Language)] = &[
    ("rs", RUST),
    ("py", PYTHON),
    ("js", JAVASCRIPT),
    ("jsx", JAVASCRIPT),
    ("mjs", JAVASCRIPT),
    ("cjs", JAVASCRIPT),
    ("ts", TYPESCRIPT),
    ("tsx", TYPESCRIPT),
    ("mts", TYPESCRIPT),
    ("cts", TYPESCRIPT),
    ("c", C),
    ("h", C),
    ("cc", CPP),
    ("cpp", CPP),
    ("cxx", CPP),
    ("hpp", CPP),
    ("hh", CPP),
    ("hxx", CPP),
    ("cs", CSHARP),
    ("go", GO),
    ("java", JAVA),
    ("kt", KOTLIN),
    ("kts", KOTLIN),
    ("swift", SWIFT),
    ("m", OBJC),
    ("mm", OBJC),
    ("sh", BASH),
    ("bash", BASH),
    ("zsh", BASH),
    ("json", JSON),
    ("jsonc", JSON),
    ("yaml", YAML),
    ("yml", YAML),
    ("toml", TOML),
    ("ini", INI),
    ("xml", XML),
    ("html", XML),
    ("htm", XML),
    ("plist", XML),
    ("css", CSS),
    ("scss", SCSS),
    ("less", LESS),
    ("sql", SQL),
    ("diff", DIFF),
    ("patch", DIFF),
    ("mk", MAKEFILE),
    ("mak", MAKEFILE),
    ("make", MAKEFILE),
    ("lua", LUA),
    ("pl", PERL),
    ("pm", PERL),
    ("php", PHP),
    ("rb", RUBY),
    ("r", R),
    ("graphql", GRAPHQL),
    ("gql", GRAPHQL),
    ("wasm", WASM),
    ("wat", WASM),
    ("vb", VBNET),
];

/// The language of a file: its name first, then its extension
/// (case-insensitive); anything else is [`PLAIN`].
pub fn language_for(path: &Path) -> Language {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return PLAIN;
    };
    if let Some((_, l)) = BY_NAME.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return *l;
    }
    // A dot-file such as `.gitignore` has no extension, so this falls
    // through to PLAIN.
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return PLAIN;
    };
    TABLE
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ext))
        .map_or(PLAIN, |(_, l)| *l)
}

/// Whether a file of `len` bytes is highlighted.
pub fn highlight_allowed(len: usize) -> bool {
    len <= MAX_HIGHLIGHT_BYTES
}

/// A `0` byte within the first 8 KiB: not a text file.
pub fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(BINARY_SNIFF_BYTES).any(|&b| b == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_come_from_the_extension_or_the_file_name() {
        let cases = [
            ("a.rs", "rust", "Rust"),
            ("a.RS", "rust", "Rust"),
            ("a.py", "python", "Python"),
            ("a.ts", "typescript", "TypeScript"),
            ("a.tsx", "typescript", "TypeScript"),
            ("a.h", "c", "C"),
            ("a.hpp", "cpp", "C++"),
            ("a.sh", "bash", "Bash"),
            ("a.zsh", "bash", "Bash"),
            ("a.json", "json", "JSON"),
            ("a.yml", "yaml", "YAML"),
            ("Cargo.toml", "ini", "TOML"),
            ("a.ini", "ini", "INI"),
            ("a.html", "xml", "HTML, XML"),
            ("Makefile", "makefile", "Makefile"),
            ("MAKEFILE", "makefile", "Makefile"),
            ("makefile", "makefile", "Makefile"),
            ("gnumakefile", "makefile", "Makefile"),
            ("a.mk", "makefile", "Makefile"),
            ("a.diff", "diff", "Diff"),
        ];
        for (p, id, name) in cases {
            assert_eq!(language_for(Path::new(p)), Language { id, name }, "{p}");
        }
        for p in [
            "Dockerfile",
            ".gitignore",
            ".zshenv",
            "a.ps1",
            "a.txt",
            "a.log",
            "a.xyz",
            "noext",
        ] {
            assert_eq!(language_for(Path::new(p)), PLAIN, "{p}");
        }
    }

    #[test]
    fn every_table_id_is_in_the_bundled_highlight_js() {
        let bundle = include_str!("../assets/highlight.min.js");
        for id in ALL_IDS {
            let key = format!("grmr_{}:", id.replace('-', "_"));
            assert!(bundle.contains(&key), "{id} is not in the common bundle");
        }
    }

    #[test]
    fn every_table_language_id_is_listed_in_all_ids() {
        for (_, l) in TABLE.iter().chain(BY_NAME) {
            assert!(ALL_IDS.contains(&l.id), "{} missing from ALL_IDS", l.id);
        }
    }

    #[test]
    fn highlight_and_binary_thresholds() {
        assert!(highlight_allowed(MAX_HIGHLIGHT_BYTES));
        assert!(!highlight_allowed(MAX_HIGHLIGHT_BYTES + 1));
        assert!(looks_binary(b"ab\0cd"));
        assert!(!looks_binary("fn main() {}\n日本語".as_bytes()));
        let mut late = vec![b'a'; 8 * 1024];
        late.push(0);
        assert!(
            !looks_binary(&late),
            "a NUL after the first 8 KiB does not count"
        );
    }
}

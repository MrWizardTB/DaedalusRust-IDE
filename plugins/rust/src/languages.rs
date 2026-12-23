//! Rust and the files around a Rust project: TOML, Markdown, JSON, YAML and shell.

use std::sync::Arc;

use daedalus_ui::platform::ext::{FileIcon, FileType, Language, Registry};

macro_rules! icon {
    ($name:literal) => {
        FileIcon {
            key: $name,
            light: include_bytes!(concat!("../assets/icons/", $name, ".svg")),
            dark: include_bytes!(concat!("../assets/icons/", $name, "_dark.svg")),
        }
    };
}

const RUST_FOLDS: &[&str] = &[
    "block",
    "declaration_list",
    "field_declaration_list",
    "ordered_field_declaration_list",
    "enum_variant_list",
    "match_block",
    "use_list",
    "token_tree",
    "arguments",
    "struct_expression",
    "field_initializer_list",
    "array_expression",
    "block_comment",
];

const RUST_WORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn",
    "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "Option", "Some", "None",
    "Result", "Ok", "Err", "String", "Vec", "Box", "println", "format", "vec",
];

/// What Structure, the breadcrumbs and Go to Symbol show.
const RUST_OUTLINE: &str = r"
(impl_item body: (declaration_list (function_item name: (identifier) @name) @method))
(trait_item body: (declaration_list (function_item name: (identifier) @name) @method))
(trait_item body: (declaration_list (function_signature_item name: (identifier) @name) @method))
(function_item name: (identifier) @name) @function
(function_signature_item name: (identifier) @name) @function
(struct_item name: (type_identifier) @name) @class
(enum_item name: (type_identifier) @name) @enum
(union_item name: (type_identifier) @name) @class
(trait_item name: (type_identifier) @name) @interface
(impl_item type: (_) @name) @type
(mod_item name: (identifier) @name) @class
(const_item name: (identifier) @name) @variable
(static_item name: (identifier) @name) @variable
(type_item name: (type_identifier) @name) @type
(macro_definition name: (identifier) @name) @function
(field_declaration name: (field_identifier) @name) @field
(enum_variant name: (identifier) @name) @field
";

/// The grammar's own colours, with numbers as numbers (it calls them built-in
/// constants, which would colour them as keywords).
fn rust_highlights() -> String {
    tree_sitter_rust::HIGHLIGHTS_QUERY
        .replace("(integer_literal) @constant.builtin", "(integer_literal) @number")
        .replace("(float_literal) @constant.builtin", "(float_literal) @number")
}

/// After `{`, `(` or `[` at the end of a line the next line goes in.
fn opens(line: &str) -> bool {
    let t = line.trim_end();
    t.ends_with('{') || t.ends_with('(') || t.ends_with('[') || t.ends_with("=>")
}

pub fn all() -> Vec<Language> {
    vec![
        Language {
            id: "rust",
            name: "Rust",
            extensions: &["rs"],
            grammar: Some(tree_sitter_rust::LANGUAGE.into()),
            highlights: rust_highlights(),
            injections: tree_sitter_rust::INJECTIONS_QUERY.into(),
            outline: RUST_OUTLINE.into(),
            folds: RUST_FOLDS,
            line_comment: Some("//"),
            block_comment: Some(("/*", "*/")),
            pairs: &[('(', ')'), ('[', ']'), ('{', '}'), ('"', '"')],
            indent: 4,
            keywords: RUST_WORDS,
            icon: Some(icon!("rust")),
            opens: Some(opens),
            ..Language::default()
        },
        Language {
            id: "toml",
            name: "TOML",
            extensions: &["toml"],
            file_names: &["Cargo.lock"],
            grammar: Some(tree_sitter_toml_ng::LANGUAGE.into()),
            highlights: tree_sitter_toml_ng::HIGHLIGHTS_QUERY.into(),
            outline: "(table [(bare_key) (dotted_key)] @name) @class \
                      (table_array_element [(bare_key) (dotted_key)] @name) @class"
                .into(),
            folds: &["table", "array", "table_array_element", "inline_table"],
            line_comment: Some("#"),
            pairs: &[('[', ']'), ('{', '}'), ('"', '"')],
            indent: 4,
            icon: Some(icon!("toml")),
            ..Language::default()
        },
        Language {
            id: "json",
            name: "JSON",
            extensions: &["json", "jsonc"],
            grammar: Some(tree_sitter_json::LANGUAGE.into()),
            highlights: r"(string) @string (number) @number (escape_sequence) @string.escape (comment) @comment
[(true) (false) (null)] @keyword (pair key: (string) @property)"
                .into(),
            outline: "(pair key: (string (string_content) @name)) @field".into(),
            folds: &["object", "array"],
            line_comment: Some("//"),
            pairs: &[('[', ']'), ('{', '}'), ('"', '"')],
            indent: 2,
            icon: Some(icon!("json")),
            ..Language::default()
        },
        Language {
            id: "markdown",
            name: "Markdown",
            extensions: &["md", "markdown"],
            grammar: Some(tree_sitter_md::LANGUAGE.into()),
            highlights: tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.into(),
            injections: tree_sitter_md::INJECTION_QUERY_BLOCK.into(),
            outline: "(section (atx_heading (inline) @name)) @heading".into(),
            folds: &["section", "fenced_code_block"],
            block_comment: Some(("<!--", "-->")),
            pairs: &[('(', ')'), ('[', ']'), ('`', '`')],
            indent: 2,
            icon: Some(icon!("markdown")),
            ..Language::default()
        },
        Language {
            id: "markdown_inline",
            name: "Markdown text",
            grammar: Some(tree_sitter_md::INLINE_LANGUAGE.into()),
            highlights: tree_sitter_md::HIGHLIGHT_QUERY_INLINE.into(),
            embedded: true,
            ..Language::default()
        },
        Language {
            id: "yaml",
            name: "YAML",
            extensions: &["yml", "yaml"],
            grammar: Some(tree_sitter_yaml::LANGUAGE.into()),
            highlights: tree_sitter_yaml::HIGHLIGHTS_QUERY.into(),
            outline: "(block_mapping_pair key: (_) @name) @field".into(),
            folds: &["block_mapping_pair", "block_sequence_item"],
            line_comment: Some("#"),
            indent: 2,
            icon: Some(icon!("yaml")),
            ..Language::default()
        },
        Language {
            id: "shellscript",
            name: "Shell",
            extensions: &["sh", "bash", "zsh"],
            grammar: Some(tree_sitter_bash::LANGUAGE.into()),
            highlights: tree_sitter_bash::HIGHLIGHT_QUERY.into(),
            outline: "(function_definition name: (word) @name) @function".into(),
            folds: &["compound_statement", "do_group", "if_statement", "case_statement"],
            line_comment: Some("#"),
            indent: 2,
            icon: Some(icon!("shell")),
            ..Language::default()
        },
    ]
}

pub fn register(r: &mut Registry) {
    r.languages.extend(all().into_iter().map(Arc::new));
    let named = |file_names: &'static [&'static str], icon: FileIcon| FileType {
        extensions: &[],
        file_names,
        patterns: &[],
        icon,
    };
    r.file_types.extend([
        named(&["Cargo.toml", "Cargo.lock"], icon!("cargo")),
        named(
            &[
                "rust-toolchain",
                "rust-toolchain.toml",
                "rustfmt.toml",
                ".rustfmt.toml",
                "clippy.toml",
                ".clippy.toml",
                "deny.toml",
                "config.toml",
            ],
            icon!("config"),
        ),
        FileType {
            extensions: &[],
            file_names: &[],
            // Integration tests and benches have folders of their own.
            patterns: &["tests/*.rs", "benches/*.rs"],
            icon: icon!("test"),
        },
        named(
            &["LICENSE", "LICENSE-MIT", "LICENSE-APACHE", "COPYING"],
            icon!("license"),
        ),
        named(&[".gitignore", ".gitattributes", ".gitmodules"], icon!("git")),
        named(
            &["Dockerfile", ".dockerignore", "docker-compose.yml", "compose.yaml"],
            icon!("docker"),
        ),
        named(&[".env", ".env.example"], icon!("env")),
        FileType {
            extensions: &["log"],
            file_names: &[],
            patterns: &[],
            icon: icon!("log"),
        },
    ]);
}

#[cfg(test)]
mod tests {
    use daedalus_ui::platform::syntax::{ItemKind, Syntaxes, Token};
    use daedalus_ui::platform::text::Buffer;

    use super::*;

    fn syntaxes() -> Syntaxes {
        let mut r = Registry::default();
        register(&mut r);
        Syntaxes::new(&r)
    }

    fn token_of(s: &Syntaxes, lang: &str, text: &str, word: &str) -> Token {
        let b = Buffer::new(text);
        let y = s.parse(lang, &b).expect("has a grammar");
        let at = text.find(word).expect("is there");
        let t = y.tokens(b.rope(), 0..text.len());
        t.iter().find(|t| t.0.contains(&at)).map(|t| t.1).expect("has a colour")
    }

    #[test]
    fn every_query_fits_its_grammar() {
        assert_eq!(syntaxes().problems, Vec::<String>::new());
    }

    #[test]
    fn rust_gets_its_colours() {
        let s = syntaxes();
        let code = "/// Doc\nfn main() { let n: u32 = 42; println!(\"hi {n}\"); } // end";
        assert_eq!(token_of(&s, "rust", code, "fn"), Token::Keyword);
        assert_eq!(token_of(&s, "rust", code, "42"), Token::Number);
        assert_eq!(token_of(&s, "rust", code, "\"hi"), Token::String);
        assert_eq!(token_of(&s, "rust", code, "// end"), Token::Comment);
        assert_eq!(token_of(&s, "toml", "[package]\nname = \"x\"", "\"x\""), Token::String);
    }

    #[test]
    fn rust_has_an_outline() {
        let s = syntaxes();
        let code =
            "struct A { b: u8 }\nimpl A { fn new() -> Self { A { b: 0 } } }\nfn main() {}\nmod m { fn inner() {} }";
        let b = Buffer::new(code);
        let items = s.parse("rust", &b).expect("parses").outline(b.rope());
        let named = |n: &str| items.iter().find(|i| i.name == n).map(|i| i.kind);
        assert_eq!(named("A"), Some(ItemKind::Class));
        assert_eq!(named("b"), Some(ItemKind::Field));
        assert_eq!(named("new"), Some(ItemKind::Method));
        assert_eq!(named("main"), Some(ItemKind::Function));
        assert_eq!(named("m"), Some(ItemKind::Class));
        assert_eq!(named("inner"), Some(ItemKind::Function));
    }

    #[test]
    fn lines_that_open() {
        assert!(opens("fn main() {"));
        assert!(opens("    Some(x) =>"));
        assert!(!opens("let x = 1;"));
    }
}

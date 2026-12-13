//! The hand-written `catasto.ctmt` declaration.
//!
//! A manifest is a catasto document: it declares `::kind(catasto, version: "0.1.0")`,
//! then the attributes of the `catasto` vocabulary it needs (shared Git repositories in
//! `::upstream(...)`, directory rules in `::zone(...)`), and maps workspace-relative paths
//! to constructor calls from the same vocabulary:
//!
//! ```text
//! ::kind(catasto, version: "0.1.0")
//! ::upstream(
//!   vocabularies: catasto.git("https://example.com/vocabularies.git", rev: main, path: vocabularies)
//! )
//!
//! "tmtroot/schema/writ.vocabulary.tmt": catasto.local("../vocabularies/writ.vocabulary.tmt")
//!
//! "tmtroot/schema/rust.vocabulary.tmt": catasto.upstream(
//!   vocabularies,
//!   path: "rust/rust.vocabulary.tmt"
//! )
//!
//! "scripts/deploy.sh": (
//!   catasto.git("https://example.com/tools.git", rev: v1, path: "deploy.sh"),
//!   executable: true
//! )
//! ```
//!
//! An upstream is resolved while the file is read, into the full `git`, `rev`
//! and `path` of [`Source::Git`] (joining the upstream's `path` in front of
//! the entry's `path`), so everything after the parse, and the lockfile, see
//! the same [`Source`] either way, while [`UpstreamRef`] keeps the declared
//! upstream provenance.

use std::collections::HashSet;
use std::path::{Component, Path};
use std::sync::LazyLock;

use anyhow::{Result, bail};
use tomet_ast::{BindingKey, Bindings, Member};
use tomet_semantics::Vocabulary;

#[cfg(test)]
mod tests;
mod types;
mod upstream;
pub mod url;
mod zone;

pub(crate) use types::check_git;
pub use types::{Managed, ManagedKind, Manifest, Source, Submodule, Symlink, UpstreamRef};
pub use upstream::{UpstreamInfo, upstreams_of};
pub use url::{UrlKind, classify};
pub use zone::{EntryRules, Zone, ZonePattern};

/// File name of the manifest, relative to the workspace root.
pub const MANIFEST_FILE: &str = "catasto.ctmt";

/// Canonical `catasto@0.1.0` vocabulary source.
pub const VOCABULARY_TMT: &str =
    include_str!("../../../../tmtroot/schema/catasto@0.1.0.vocabulary.tmt");

static VOCABULARY: LazyLock<Vocabulary> = LazyLock::new(|| {
    let doc = tomet_ast_parser::parse_document(VOCABULARY_TMT)
        .expect("embedded catasto@0.1.0.vocabulary.tmt must parse");
    Vocabulary::from_file(&doc).expect("embedded catasto@0.1.0.vocabulary.tmt must be a vocabulary")
});

/// Returns the parsed canonical `catasto@0.1.0` vocabulary.
pub fn vocabulary() -> &'static Vocabulary {
    &VOCABULARY
}

/// Fails when `expected` is missing from `root` but a file whose name differs from it only in case is there.
///
/// The names catasto reads are exact. On a case-sensitive filesystem `Catasto.ctmt` would otherwise be read as
/// "no manifest" without a word, while on a case-insensitive one it would work, so one tree would behave
/// differently from one machine to the next.
pub fn reject_misnamed(root: &Path, expected: &str) -> Result<()> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if name != expected && name.eq_ignore_ascii_case(expected) {
            bail!("found {name}, but catasto reads only {expected}: rename it");
        }
    }
    Ok(())
}

/// Returns `true` if `path` is non-empty, relative, and does not climb above its base (`..`).
pub fn is_relative_inside(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

pub fn is_inside_workspace(path: &Path) -> bool {
    is_relative_inside(path)
}

/// Recursively flattens `bindings` by concatenating each nested scope key directly onto
/// its parent prefix with no separator (`"{prefix}{key}"`).
///
/// Empty scopes emit zero entries and are ignored. Returns an error if two entries
/// produce the same concatenated key.
pub(crate) fn flatten_bindings<'a, V, K: BindingKey>(
    bindings: &'a Bindings<V, K>,
    item_kind: &str,
) -> Result<Vec<(String, &'a V)>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    flatten_bindings_inner(bindings, "", item_kind, &mut seen, &mut out)?;
    Ok(out)
}

fn flatten_bindings_inner<'a, V, K: BindingKey>(
    bindings: &'a Bindings<V, K>,
    prefix: &str,
    item_kind: &str,
    seen: &mut HashSet<String>,
    out: &mut Vec<(String, &'a V)>,
) -> Result<()> {
    for (key, member) in bindings.entries() {
        let Some(name) = key.as_name() else {
            bail!("{item_kind} key must be a name, not `{key}`");
        };
        let full_key = format!("{prefix}{name}");
        match member {
            Member::Scope(scope) => {
                flatten_bindings_inner(scope.bindings(), &full_key, item_kind, seen, out)?;
            }
            Member::Value(val) => {
                if !seen.insert(full_key.clone()) {
                    bail!("{item_kind} `{full_key}` is declared twice");
                }
                out.push((full_key, val));
            }
        }
    }
    Ok(())
}

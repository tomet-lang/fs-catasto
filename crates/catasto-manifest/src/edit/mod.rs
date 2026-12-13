//! Edits to the text of `catasto.ctmt` that leave the rest of the file as the
//! user wrote it.
//!
//! Powered by [`cotomet_edit::Document`], these functions perform targeted
//! CST-based edits to header declarations (`::kind`, `::upstream`) and body
//! entries (including arbitrarily nested scopes), preserving comments, blank
//! lines, indentation, and untouched entries byte-for-byte.
//!
//! None of them judges the semantic validity of the result. A caller parses the
//! new text with [`crate::Manifest::parse`] before writing anything, so an edit
//! that makes the file invalid is refused and the file is untouched.

use anyhow::{Result, anyhow, bail};
use cotomet::{Bindings, Member, Tuple, Value};
use cotomet_edit::Document;
use tomet_scalar::Scalar;

#[cfg(test)]
mod tests;

/// Where a managed file comes from, as the text of one entry writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceText {
    /// `catasto.upstream(name, path: "...")` or `catasto.upstream(name)`
    Upstream {
        name: String,
        path: Option<String>,
        keep_symlink: bool,
        submodule: bool,
    },
    /// `catasto.git("...", rev: ..., path: "...")`
    Git {
        git: String,
        rev: String,
        path: Option<String>,
        keep_symlink: bool,
        submodule: bool,
    },
    /// `catasto.local("relative/path")`
    Local { path: String },
}

impl SourceText {
    fn keep_symlink(&self) -> bool {
        match self {
            Self::Upstream { keep_symlink, .. } | Self::Git { keep_symlink, .. } => *keep_symlink,
            Self::Local { .. } => false,
        }
    }

    fn submodule(&self) -> bool {
        match self {
            Self::Upstream { submodule, .. } | Self::Git { submodule, .. } => *submodule,
            Self::Local { .. } => false,
        }
    }
}

/// What `::upstream(...)` says about one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpstreamText {
    pub git: String,
    pub rev: String,
    pub path: Option<String>,
}

/// The outcome of declaring an entry in the manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddOutcome {
    /// A new entry was added.
    Added,
    /// An existing entry's source was replaced.
    Replaced,
    /// The entry already had the given source; the manifest was unchanged.
    Unchanged,
}

/// The kind of item that was already declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeclaredKind {
    Entry,
    Upstream,
}

/// An entry or upstream is already declared in the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlreadyDeclared {
    pub dest: String,
    pub kind: DeclaredKind,
}

impl AlreadyDeclared {
    pub fn entry(dest: impl Into<String>) -> Self {
        Self {
            dest: dest.into(),
            kind: DeclaredKind::Entry,
        }
    }

    pub fn upstream(name: impl Into<String>) -> Self {
        Self {
            dest: name.into(),
            kind: DeclaredKind::Upstream,
        }
    }
}

impl std::fmt::Display for AlreadyDeclared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.kind {
            DeclaredKind::Entry => write!(
                f,
                "{} is already declared (use --force to replace its source)",
                self.dest
            ),
            DeclaredKind::Upstream => write!(
                f,
                "upstream `{}` is already declared (use --force to replace it)",
                self.dest
            ),
        }
    }
}

impl std::error::Error for AlreadyDeclared {}

/// Declares `dest` with `source`, or replaces its source in place if `force`.
///
/// When inserting a new entry, places it inside the existing scope whose
/// concatenated key prefix is the longest strict prefix of `dest`, or at the
/// root when no scope matches.
pub fn add_or_replace_entry(
    text: &str,
    dest: &str,
    source: &SourceText,
    force: bool,
) -> Result<(String, AddOutcome)> {
    let mut doc = Document::parse(text).map_err(|e| anyhow!("{e}"))?;

    if let Some((nested_path, existing_val)) = find_existing_path(doc.body().bindings(), dest) {
        if !force {
            return Err(anyhow::Error::new(AlreadyDeclared::entry(dest)));
        }
        let existing_exec = extract_existing_executable(existing_val);
        let new_val = entry_value(source, existing_exec);

        if existing_val == &new_val {
            if has_kind_catasto(&doc) {
                return Ok((text.to_owned(), AddOutcome::Unchanged));
            }
        } else {
            let path_refs: Vec<&str> = nested_path.iter().map(String::as_str).collect();
            doc.set(&path_refs, Member::Value(new_val))
                .map_err(|e| anyhow!("{e}"))?;
        }

        doc = ensure_kind_catasto(doc)?;
        let outcome = if doc.as_str() == text {
            AddOutcome::Unchanged
        } else {
            AddOutcome::Replaced
        };
        return Ok((doc.as_str().to_owned(), outcome));
    }

    doc = ensure_kind_catasto(doc)?;
    if doc.body().is_empty() && !doc.as_str().is_empty() && !doc.as_str().ends_with("\n\n") {
        let mut padded = doc.as_str().to_owned();
        if !padded.ends_with('\n') {
            padded.push('\n');
        }
        padded.push('\n');
        doc = Document::parse(&padded).map_err(|e| anyhow!("{e}"))?;
    }

    let insert_path = target_insert_path(doc.body().bindings(), dest);
    let path_refs: Vec<&str> = insert_path.iter().map(String::as_str).collect();
    let new_val = entry_value(source, None);
    doc.set(&path_refs, Member::Value(new_val))
        .map_err(|e| anyhow!("{e}"))?;
    Ok((doc.as_str().to_owned(), AddOutcome::Added))
}

/// Declares `dest` with `source`.
pub fn add_entry(text: &str, dest: &str, source: &SourceText) -> Result<String> {
    add_or_replace_entry(text, dest, source, false).map(|(text, _)| text)
}

/// Undeclares `dest`, pruning empty parent scopes that contain no comments.
pub fn remove_entry(text: &str, dest: &str) -> Result<String> {
    let mut doc = Document::parse(text).map_err(|e| anyhow!("{e}"))?;
    let Some((nested_path, _)) = find_existing_path(doc.body().bindings(), dest) else {
        bail!("{dest} is not declared");
    };
    let path_refs: Vec<&str> = nested_path.iter().map(String::as_str).collect();
    doc.remove(&path_refs).map_err(|e| anyhow!("{e}"))?;
    Ok(doc.as_str().to_owned())
}

/// Names a place in `::upstream(...)`, creating the declaration when there is none.
pub fn add_upstream(text: &str, name: &str, upstream: &UpstreamText) -> Result<String> {
    add_or_replace_upstream(text, name, upstream, false).map(|(text, _)| text)
}

/// Names a place in `::upstream(...)`, or replaces its definition in place if `force`.
///
/// Supports nested scopes inside `::upstream(...)`: replaces at the exact nested
/// path when `name` already exists, or inserts into the scope with the longest
/// strict prefix match when adding a new upstream.
pub fn add_or_replace_upstream(
    text: &str,
    name: &str,
    upstream: &UpstreamText,
    force: bool,
) -> Result<(String, AddOutcome)> {
    if name.is_empty() || !name.chars().all(is_upstream_name_char) {
        bail!("an upstream name is letters, digits, `_`, `-` and `/`: {name:?}");
    }

    let mut doc = Document::parse(text).map_err(|e| anyhow!("{e}"))?;
    let attr_name = upstream_attr_name(&doc);

    if let Some(attr) = doc.attribute(attr_name) {
        let Some(ast_args) = attr.args.as_ref() else {
            bail!("`::{attr_name}` has no parentheses to add to");
        };
        let pure_args = Tuple::try_from(ast_args.clone()).map_err(|e| anyhow!("{e}"))?;
        let new_val = upstream_value(upstream);

        if let Some((nested_path, existing_val)) = find_existing_path(pure_args.bindings(), name) {
            if !force {
                return Err(anyhow::Error::new(AlreadyDeclared::upstream(name)));
            }
            if existing_val == &new_val {
                if has_kind_catasto(&doc) {
                    return Ok((text.to_owned(), AddOutcome::Unchanged));
                }
            } else {
                let path_refs: Vec<&str> = nested_path.iter().map(String::as_str).collect();
                doc.set_attribute_arg(attr_name, &path_refs, Member::Value(new_val))
                    .map_err(|e| anyhow!("{e}"))?;
            }
            doc = ensure_kind_catasto(doc)?;
            let outcome = if doc.as_str() == text {
                AddOutcome::Unchanged
            } else {
                AddOutcome::Replaced
            };
            return Ok((doc.as_str().to_owned(), outcome));
        }

        doc = ensure_kind_catasto(doc)?;
        let insert_path = target_insert_path(pure_args.bindings(), name);
        let path_refs: Vec<&str> = insert_path.iter().map(String::as_str).collect();
        doc.set_attribute_arg(attr_name, &path_refs, Member::Value(new_val))
            .map_err(|e| anyhow!("{e}"))?;
        return Ok((doc.as_str().to_owned(), AddOutcome::Added));
    }

    doc = ensure_kind_catasto(doc)?;
    let new_val = upstream_value(upstream);
    doc.set_attribute_arg(attr_name, &[name], Member::Value(new_val))
        .map_err(|e| anyhow!("{e}"))?;
    Ok((doc.as_str().to_owned(), AddOutcome::Added))
}

/// Drops a place from `::upstream(...)`; removes the declaration when it becomes
/// empty without interior comments.
pub fn remove_upstream(text: &str, name: &str) -> Result<String> {
    let mut doc = Document::parse(text).map_err(|e| anyhow!("{e}"))?;
    for attr_name in ["upstream", "catasto.upstream"] {
        let Some(attr) = doc.attribute(attr_name) else {
            continue;
        };
        let Some(ast_args) = attr.args.as_ref() else {
            continue;
        };
        let pure_args = Tuple::try_from(ast_args.clone()).map_err(|e| anyhow!("{e}"))?;
        let Some((nested_path, _)) = find_existing_path(pure_args.bindings(), name) else {
            continue;
        };
        let path_refs: Vec<&str> = nested_path.iter().map(String::as_str).collect();
        doc.remove_attribute_arg(attr_name, &path_refs)
            .map_err(|e| anyhow!("{e}"))?;
        return Ok(doc.as_str().to_owned());
    }
    bail!("upstream `{name}` is not declared");
}

/// Whether some entry of `text` names `upstream` via `catasto.upstream(...)`.
pub fn upstream_is_used(text: &str, upstream: &str) -> Result<Vec<String>> {
    let manifest = crate::Manifest::parse(text)?;
    Ok(manifest
        .managed
        .iter()
        .filter(|m| m.upstream().is_some_and(|u| u.name == upstream))
        .map(|m| m.path.to_string_lossy().into_owned())
        .collect())
}

fn is_upstream_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/')
}

fn upstream_attr_name(doc: &Document) -> &'static str {
    if doc.attribute("upstream").is_some() {
        "upstream"
    } else if doc.attribute("catasto.upstream").is_some() {
        "catasto.upstream"
    } else {
        "upstream"
    }
}

/// Walks `bindings` recursively to find the exact nested key path whose
/// concatenated key equals `target`.
fn find_existing_path<'a>(
    bindings: &'a Bindings,
    target: &str,
) -> Option<(Vec<String>, &'a Value)> {
    let mut path = Vec::new();
    find_existing_path_inner(bindings, "", target, &mut path)
}

fn find_existing_path_inner<'a>(
    bindings: &'a Bindings,
    prefix: &str,
    target: &str,
    path: &mut Vec<String>,
) -> Option<(Vec<String>, &'a Value)> {
    for (key, member) in bindings.entries() {
        let full = format!("{prefix}{key}");
        match member {
            Member::Scope(scope) => {
                if target.starts_with(&full) {
                    path.push(key.clone());
                    if let Some(found) =
                        find_existing_path_inner(scope.bindings(), &full, target, path)
                    {
                        return Some(found);
                    }
                    path.pop();
                }
            }
            Member::Value(val) => {
                if full == target {
                    path.push(key.clone());
                    return Some((path.clone(), val));
                }
            }
        }
    }
    None
}

/// Computes the nested insertion path for `target`: if any existing scope's
/// concatenated prefix `P` is a strict prefix of `target`
/// (`target.starts_with(&P) && target.len() > P.len()`), inserts `&target[P.len()..]`
/// into the scope with the longest such `P`; otherwise inserts `[target]` at root.
fn target_insert_path(bindings: &Bindings, target: &str) -> Vec<String> {
    let mut best: Option<(Vec<String>, usize)> = None;
    let mut path = Vec::new();
    find_longest_prefix_scope(bindings, "", target, &mut path, &mut best);
    match best {
        Some((mut scope_path, prefix_len)) => {
            scope_path.push(target[prefix_len..].to_owned());
            scope_path
        }
        None => vec![target.to_owned()],
    }
}

fn find_longest_prefix_scope(
    bindings: &Bindings,
    prefix: &str,
    target: &str,
    path: &mut Vec<String>,
    best: &mut Option<(Vec<String>, usize)>,
) {
    for (key, member) in bindings.entries() {
        let Member::Scope(scope) = member else {
            continue;
        };
        let full = format!("{prefix}{key}");
        if !target.starts_with(&full) {
            continue;
        }
        path.push(key.clone());
        if target.len() > full.len() && best.as_ref().is_none_or(|(_, len)| full.len() > *len) {
            *best = Some((path.clone(), full.len()));
        }
        find_longest_prefix_scope(scope.bindings(), &full, target, path, best);
        path.pop();
    }
}

fn has_kind_catasto(doc: &Document) -> bool {
    doc.header().iter().any(|attr| {
        if !attr.name.is_bare_named("kind") {
            return false;
        }
        let Some(args) = &attr.args else {
            return false;
        };
        let kind = args.get("kind").or_else(|| args.nth_unnamed(0));
        matches!(kind, Some(tomet_ast::Value::Scalar(Scalar::Text(ns))) if ns == "catasto")
    })
}

fn ensure_kind_catasto(doc: Document) -> Result<Document> {
    if has_kind_catasto(&doc) {
        return Ok(doc);
    }
    let src = doc.as_str();
    let kind_line = "::kind(catasto, version: \"0.1.0\")\n";

    let next = if let Some(first_decl) = doc.header().first() {
        let at = line_start(src, first_decl.span.start);
        splice(src, at..at, kind_line)
    } else if doc.body().is_empty() {
        if src.trim().is_empty() {
            kind_line.to_owned()
        } else {
            let gap = if src.ends_with("\n\n") {
                ""
            } else if src.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            format!("{src}{gap}{kind_line}")
        }
    } else {
        let at = first_content_line_start(src);
        splice(src, at..at, &format!("{kind_line}\n"))
    };

    Document::parse(&next).map_err(|e| anyhow!("{e}"))
}

fn line_start(src: &str, offset: usize) -> usize {
    src[..offset].rfind('\n').map_or(0, |i| i + 1)
}

fn first_content_line_start(src: &str) -> usize {
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        let trimmed = line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with("//") {
            return offset;
        }
        offset += line.len();
    }
    src.len()
}

fn splice(src: &str, range: std::ops::Range<usize>, replacement: &str) -> String {
    let mut out = String::with_capacity(src.len() - range.len() + replacement.len());
    out.push_str(&src[..range.start]);
    out.push_str(replacement);
    out.push_str(&src[range.end..]);
    out
}

fn extract_existing_executable(existing: &Value) -> Option<bool> {
    let Value::Tuple(tuple) = existing else {
        return None;
    };
    tuple.get("executable").and_then(Value::as_bool)
}

fn source_call_value(source: &SourceText) -> Value {
    match source {
        SourceText::Upstream { name, path, .. } => {
            let mut bindings = Bindings::new();
            if let Some(p) = path {
                bindings.set_value("path", Value::from(p.as_str()));
            }
            let args = Tuple::try_from_parts([Value::from(name.as_str())], bindings)
                .expect("unique upstream args");
            Value::Constructor("catasto.upstream".to_owned(), args)
        }
        SourceText::Git { git, rev, path, .. } => {
            let mut bindings = Bindings::new();
            bindings.set_value("rev", Value::from(rev.as_str()));
            if let Some(p) = path {
                bindings.set_value("path", Value::from(p.as_str()));
            }
            let args = Tuple::try_from_parts([Value::from(git.as_str())], bindings)
                .expect("unique git args");
            Value::Constructor("catasto.git".to_owned(), args)
        }
        SourceText::Local { path } => {
            let args = Tuple::from_unnamed([Value::from(path.as_str())]);
            Value::Constructor("catasto.local".to_owned(), args)
        }
    }
}

fn entry_value(source: &SourceText, existing_executable: Option<bool>) -> Value {
    let call = source_call_value(source);
    let submodule = source.submodule();
    let keep_symlink = source.keep_symlink();
    let executable = if submodule { None } else { existing_executable };

    let mut bindings = Bindings::new();
    if let Some(exec) = executable {
        bindings.set_value("executable", Value::from(exec));
    }
    if keep_symlink {
        bindings.set_value("symlink", Value::from("keep"));
    }
    if submodule {
        bindings.set_value("submodule", Value::from(true));
    }

    if bindings.is_empty() {
        call
    } else {
        let tuple = Tuple::try_from_parts([call], bindings).expect("unique entry options");
        Value::Tuple(tuple)
    }
}

fn upstream_value(upstream: &UpstreamText) -> Value {
    let mut bindings = Bindings::new();
    bindings.set_value("rev", Value::from(upstream.rev.as_str()));
    if let Some(path) = &upstream.path {
        bindings.set_value("path", Value::from(path.as_str()));
    }
    let args =
        Tuple::try_from_parts([Value::from(upstream.git.as_str())], bindings).expect("unique args");
    Value::Constructor("catasto.git".to_owned(), args)
}

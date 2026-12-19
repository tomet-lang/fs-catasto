use super::*;
use crate::Manifest;

const VOCAB: &str = "\
// The files catasto manages in this workspace.
::kind(catasto, version: \"0.1.0\")
::upstream(
  vocabularies: catasto.git(\"https://example.com/v.git\", rev: main, path: vocabularies)
)

// the rust one
\"schema/rust.tmt\": catasto.upstream(vocabularies, path: \"rust/rust.tmt\")
\"schema/writ.tmt\": catasto.upstream(vocabularies, path: \"writ/writ.tmt\")
";

fn up(name: &str, path: &str) -> SourceText {
    SourceText::Upstream {
        name: name.into(),
        path: Some(path.into()),
        keep_symlink: false,
        submodule: false,
    }
}

#[test]
fn an_entry_is_added_after_the_last_and_the_rest_is_untouched() {
    let text = add_entry(VOCAB, "schema/ui.tmt", &up("vocabularies", "ui/ui.tmt")).unwrap();
    assert!(text.starts_with(VOCAB), "{text}");
    assert!(
        text.ends_with("\"schema/ui.tmt\": catasto.upstream(vocabularies, path: ui/ui.tmt)\n")
            || text.ends_with(
                "\"schema/ui.tmt\": catasto.upstream(vocabularies, path: \"ui/ui.tmt\")\n"
            ),
        "{text}"
    );
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn the_first_entry_inserts_kind_and_goes_below_a_blank_line() {
    let text = add_entry(
        "// nothing yet\n",
        "a.tmt",
        &SourceText::Local {
            path: "../a.tmt".into(),
        },
    )
    .unwrap();
    assert_eq!(
        text,
        "// nothing yet\n\n::kind(catasto, version: \"0.1.0\")\n\n\"a.tmt\": catasto.local(../a.tmt)\n"
    );
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn adding_to_empty_manifest_inserts_kind_and_entry() {
    let text = add_entry(
        "",
        "a.tmt",
        &SourceText::Local {
            path: "../a.tmt".into(),
        },
    )
    .unwrap();
    assert_eq!(
        text,
        "::kind(catasto, version: \"0.1.0\")\n\n\"a.tmt\": catasto.local(../a.tmt)\n"
    );
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn an_entry_is_not_added_twice() {
    let err = add_entry(VOCAB, "schema/rust.tmt", &up("v", "p")).unwrap_err();
    assert!(err.to_string().contains("already declared"), "{err}");
}

#[test]
fn a_removed_entry_preserves_surrounding_comments_and_siblings() {
    let text = remove_entry(VOCAB, "schema/rust.tmt").unwrap();
    assert!(!text.contains("schema/rust.tmt"), "{text}");
    assert!(text.contains("// the rust one"), "{text}");
    assert!(text.contains("// The files catasto manages"));
    assert!(text.contains("schema/writ.tmt"));
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn the_comment_that_opens_the_file_is_not_an_entrys() {
    let text = "// about this file\n::kind(catasto, version: \"0.1.0\")\n\n\"a.tmt\": catasto.local(\"x\")\n";
    assert_eq!(
        remove_entry(text, "a.tmt").unwrap(),
        "// about this file\n::kind(catasto, version: \"0.1.0\")\n\n"
    );
}

#[test]
fn removing_what_is_not_there_says_so() {
    let err = remove_entry(VOCAB, "nope.tmt").unwrap_err();
    assert!(err.to_string().contains("not declared"), "{err}");
}

#[test]
fn a_value_with_parens_and_strings_inside_is_read_whole() {
    let text = "::kind(catasto, version: \"0.1.0\")\n\n\"a\": (\n  catasto.git(\"https://x/).git\", rev: main, path: \"p // q\"), // trailing\n  executable: true\n)\n\"b\": catasto.local(\"y\")\n";
    let after = remove_entry(text, "a").unwrap();
    assert_eq!(
        after,
        "::kind(catasto, version: \"0.1.0\")\n\n\"b\": catasto.local(\"y\")\n"
    );
}

#[test]
fn an_upstream_goes_above_the_closing_paren_of_a_block_on_lines_of_its_own() {
    let text = add_upstream(
        VOCAB,
        "shared",
        &UpstreamText {
            git: "https://example.com/s.git".into(),
            rev: "v1".into(),
            path: None,
        },
    )
    .unwrap();
    assert!(
        text.contains(
            "  vocabularies: catasto.git(\"https://example.com/v.git\", rev: main, path: vocabularies)\n  shared: catasto.git(\"https://example.com/s.git\", rev: v1)\n)\n"
        ),
        "{text}"
    );
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn a_block_on_one_line_preserves_inline_style_when_it_gains_a_place() {
    let one = "::kind(catasto, version: \"0.1.0\")\n::upstream(a: catasto.git(\"https://x/a.git\", rev: main))\n\n\"f\": catasto.upstream(a, path: \"p\")\n";
    let text = add_upstream(
        one,
        "b",
        &UpstreamText {
            git: "https://x/b.git".into(),
            rev: "main".into(),
            path: Some("dir/sub".into()),
        },
    )
    .unwrap();
    assert!(
        text.starts_with(
            "::kind(catasto, version: \"0.1.0\")\n::upstream(a: catasto.git(\"https://x/a.git\", rev: main), b: catasto.git(\"https://x/b.git\", rev: main, path: dir/sub))\n"
        ),
        "{text}"
    );
    assert!(Manifest::parse(&text).is_ok(), "{text}");
}

#[test]
fn the_first_upstream_creates_the_declaration_and_kind_above_the_entries() {
    let text = add_upstream(
        "// header\n\n\"f\": catasto.local(\"x\")\n",
        "v",
        &UpstreamText {
            git: "https://x/v.git".into(),
            rev: "main".into(),
            path: None,
        },
    )
    .unwrap();
    assert!(
        text.starts_with(
            "// header\n\n::kind(catasto, version: \"0.1.0\")\n::upstream(v: catasto.git(\"https://x/v.git\", rev: main))\n\n\"f\""
        ),
        "{text}"
    );
    assert!(Manifest::parse(&text).is_ok(), "{text}");
}

#[test]
fn a_rev_that_reads_as_a_number_is_quoted() {
    let text = add_upstream(
        "",
        "v",
        &UpstreamText {
            git: "https://x/v.git".into(),
            rev: "1.2".into(),
            path: None,
        },
    )
    .unwrap();
    assert!(text.contains("rev: \"1.2\""), "{text}");
    assert!(
        text.contains("::kind(catasto, version: \"0.1.0\")"),
        "{text}"
    );
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn an_upstream_is_removed_and_the_declaration_goes_with_the_last() {
    let two = add_upstream(
        VOCAB,
        "shared",
        &UpstreamText {
            git: "https://example.com/s.git".into(),
            rev: "main".into(),
            path: None,
        },
    )
    .unwrap();
    let one = remove_upstream(&two, "shared").unwrap();
    assert_eq!(one, VOCAB);

    let none = remove_upstream(
        "::kind(catasto, version: \"0.1.0\")\n::upstream(\n  a: catasto.git(\"https://x/a.git\", rev: main)\n)\n\n\"f\": catasto.local(\"x\")\n",
        "a",
    )
    .unwrap();
    assert_eq!(
        none,
        "::kind(catasto, version: \"0.1.0\")\n\n\"f\": catasto.local(\"x\")\n"
    );
}

#[test]
fn who_uses_an_upstream_is_found_in_the_entries() {
    assert_eq!(
        upstream_is_used(VOCAB, "vocabularies").unwrap(),
        ["schema/rust.tmt", "schema/writ.tmt"]
    );
    assert!(upstream_is_used(VOCAB, "other").unwrap().is_empty());

    let mixed = "::kind(catasto, version: \"0.1.0\")\n\
                 ::upstream(a: catasto.git(\"https://x/a.git\", rev: main))\n\
                 // catasto.upstream(a, path: \"ignored-comment\")\n\
                 \"p1\": (catasto.upstream(upstream: \"a\", path: \"one\"), executable: true)\n\
                 \"p2\": catasto.local(\"upstream: a\")\n\
                 \"p3\": (catasto.upstream(a), submodule: true)\n";
    assert_eq!(upstream_is_used(mixed, "a").unwrap(), ["p1", "p3"]);
}

#[test]
fn a_name_with_punctuation_is_refused() {
    let err = add_upstream(
        "",
        "a b",
        &UpstreamText {
            git: "https://x".into(),
            rev: "main".into(),
            path: None,
        },
    )
    .unwrap_err();
    assert!(err.to_string().contains("upstream name"), "{err}");
}

#[test]
fn entry_value_with_and_without_keep_symlink_and_optional_path() {
    let base = "::kind(catasto, version: \"0.1.0\")\n::upstream(commonfiles: catasto.git(\"https://example.com/c.git\", rev: main))\n";

    let cases: &[(&str, SourceText)] = &[
        (
            "CLAUDE.md",
            SourceText::Upstream {
                name: "commonfiles".into(),
                path: Some("CLAUDE.md".into()),
                keep_symlink: false,
                submodule: false,
            },
        ),
        (
            "CLAUDE.md",
            SourceText::Upstream {
                name: "commonfiles".into(),
                path: Some("CLAUDE.md".into()),
                keep_symlink: true,
                submodule: false,
            },
        ),
        (
            "dir",
            SourceText::Upstream {
                name: "commonfiles".into(),
                path: None,
                keep_symlink: false,
                submodule: false,
            },
        ),
        (
            "dir",
            SourceText::Upstream {
                name: "commonfiles".into(),
                path: None,
                keep_symlink: true,
                submodule: false,
            },
        ),
        (
            "vendor/sub",
            SourceText::Upstream {
                name: "commonfiles".into(),
                path: Some("sub".into()),
                keep_symlink: false,
                submodule: true,
            },
        ),
        (
            "bin/tool",
            SourceText::Git {
                git: "https://example.com/repo.git".into(),
                rev: "main".into(),
                path: Some("bin/tool".into()),
                keep_symlink: false,
                submodule: false,
            },
        ),
        (
            "bin/tool",
            SourceText::Git {
                git: "https://example.com/repo.git".into(),
                rev: "main".into(),
                path: Some("bin/tool".into()),
                keep_symlink: true,
                submodule: false,
            },
        ),
        (
            "vendor/repo",
            SourceText::Git {
                git: "https://example.com/repo.git".into(),
                rev: "main".into(),
                path: None,
                keep_symlink: false,
                submodule: false,
            },
        ),
    ];

    for (dest, src) in cases {
        let text = add_entry(base, dest, src).unwrap();
        let parsed = Manifest::parse(&text).unwrap_or_else(|e| panic!("{dest}: {e}\n{text}"));
        assert_eq!(parsed.managed.len(), 1);
        assert_eq!(parsed.managed[0].path.to_str(), Some(*dest));
        assert_eq!(parsed.managed[0].is_submodule(), src.submodule());
        if !src.submodule() {
            assert_eq!(
                parsed.managed[0].symlink(),
                Some(if src.keep_symlink() {
                    crate::Symlink::Keep
                } else {
                    crate::Symlink::Follow
                })
            );
        }
    }

    // Verify added entry with symlink: keep parses cleanly
    let text = add_entry(
        VOCAB,
        "link.tmt",
        &SourceText::Upstream {
            name: "vocabularies".into(),
            path: Some("rust/rust.tmt".into()),
            keep_symlink: true,
            submodule: false,
        },
    )
    .unwrap();
    assert!(Manifest::parse(&text).is_ok());
}

#[test]
fn add_or_replace_entry_keeps_position_comment_and_executable_in_tuple() {
    let manifest = "\
// A comment before the entries
::kind(catasto, version: \"0.1.0\")
::upstream(
  vocabularies: catasto.git(\"https://example.com/v.git\", rev: main)
)

\"first.tmt\": catasto.local(\"old/first.tmt\")

// A comment on the target entry
\"target.sh\": (
  catasto.local(\"old/target.sh\"),
  executable: true
)

// A comment on the bare target
\"bare.tmt\": catasto.local(\"old/bare.tmt\")
";

    let new_source = SourceText::Upstream {
        name: "vocabularies".into(),
        path: Some("new/target.sh".into()),
        keep_symlink: false,
        submodule: false,
    };

    // 1. without force: fails with AlreadyDeclared
    let err = add_or_replace_entry(manifest, "target.sh", &new_source, false).unwrap_err();
    let already = err
        .downcast_ref::<AlreadyDeclared>()
        .expect("downcast to AlreadyDeclared");
    assert_eq!(already.dest, "target.sh");
    assert_eq!(
        err.to_string(),
        "target.sh is already declared (use --force to replace its source)"
    );

    // 2. with force on tuple entry: replaces call and keeps comment and executable: true
    let (replaced_text, outcome) =
        add_or_replace_entry(manifest, "target.sh", &new_source, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced_text,
        "\
// A comment before the entries
::kind(catasto, version: \"0.1.0\")
::upstream(
  vocabularies: catasto.git(\"https://example.com/v.git\", rev: main)
)

\"first.tmt\": catasto.local(\"old/first.tmt\")

// A comment on the target entry
\"target.sh\": (
  catasto.upstream(vocabularies, path: new/target.sh)
  executable: true
)

// A comment on the bare target
\"bare.tmt\": catasto.local(\"old/bare.tmt\")
"
    );
    assert!(Manifest::parse(&replaced_text).is_ok());

    // 3. replacing with an equal source returns the same text (Unchanged)
    let (unchanged_text, outcome) =
        add_or_replace_entry(&replaced_text, "target.sh", &new_source, true).unwrap();
    assert_eq!(outcome, AddOutcome::Unchanged);
    assert_eq!(unchanged_text, replaced_text);

    // 4. with force on bare call entry: replaces whole call
    let bare_source = SourceText::Local {
        path: "new/bare.tmt".into(),
    };
    let (replaced_bare, outcome) =
        add_or_replace_entry(&replaced_text, "bare.tmt", &bare_source, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert!(
        replaced_bare.contains("\"bare.tmt\": catasto.local(new/bare.tmt)"),
        "{replaced_bare}"
    );
    assert!(Manifest::parse(&replaced_bare).is_ok());
}

#[test]
fn add_or_replace_upstream_multiline_block() {
    let manifest = "\
::kind(catasto, version: \"0.1.0\")
::upstream(
  // comment above first
  first: catasto.git(\"https://example.com/first.git\", rev: v1)
  // comment above middle
  middle: catasto.git(\"https://example.com/middle.git\", rev: v1)
  // comment above last
  last: catasto.git(\"https://example.com/last.git\", rev: v1)
)

\"a.tmt\": catasto.upstream(middle, path: \"a.tmt\")
";

    let new_middle = UpstreamText {
        git: "https://example.com/new-middle.git".into(),
        rev: "v2".into(),
        path: Some("subdir".into()),
    };

    // 1. without force: fails with AlreadyDeclared
    let err = add_or_replace_upstream(manifest, "middle", &new_middle, false).unwrap_err();
    let already = err
        .downcast_ref::<AlreadyDeclared>()
        .expect("downcast to AlreadyDeclared");
    assert_eq!(already.dest, "middle");
    assert_eq!(already.kind, DeclaredKind::Upstream);
    assert_eq!(
        err.to_string(),
        "upstream `middle` is already declared (use --force to replace it)"
    );

    // 2. with force on middle: replaces definition, keeps comment and position
    let (replaced_middle, outcome) =
        add_or_replace_upstream(manifest, "middle", &new_middle, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced_middle,
        "\
::kind(catasto, version: \"0.1.0\")
::upstream(
  // comment above first
  first: catasto.git(\"https://example.com/first.git\", rev: v1)
  // comment above middle
  middle: catasto.git(\"https://example.com/new-middle.git\", rev: v2, path: subdir)
  // comment above last
  last: catasto.git(\"https://example.com/last.git\", rev: v1)
)

\"a.tmt\": catasto.upstream(middle, path: \"a.tmt\")
"
    );
    assert!(Manifest::parse(&replaced_middle).is_ok());

    // 3. identical definition returns same text (Unchanged)
    let (unchanged, outcome) =
        add_or_replace_upstream(&replaced_middle, "middle", &new_middle, true).unwrap();
    assert_eq!(outcome, AddOutcome::Unchanged);
    assert_eq!(unchanged, replaced_middle);

    // 4. replace first
    let new_first = UpstreamText {
        git: "https://example.com/new-first.git".into(),
        rev: "main".into(),
        path: None,
    };
    let (replaced_first, outcome) =
        add_or_replace_upstream(&replaced_middle, "first", &new_first, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced_first,
        "\
::kind(catasto, version: \"0.1.0\")
::upstream(
  // comment above first
  first: catasto.git(\"https://example.com/new-first.git\", rev: main)
  // comment above middle
  middle: catasto.git(\"https://example.com/new-middle.git\", rev: v2, path: subdir)
  // comment above last
  last: catasto.git(\"https://example.com/last.git\", rev: v1)
)

\"a.tmt\": catasto.upstream(middle, path: \"a.tmt\")
"
    );
    assert!(Manifest::parse(&replaced_first).is_ok());

    // 5. replace last
    let new_last = UpstreamText {
        git: "https://example.com/new-last.git".into(),
        rev: "v3".into(),
        path: None,
    };
    let (replaced_last, outcome) =
        add_or_replace_upstream(&replaced_first, "last", &new_last, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced_last,
        "\
::kind(catasto, version: \"0.1.0\")
::upstream(
  // comment above first
  first: catasto.git(\"https://example.com/new-first.git\", rev: main)
  // comment above middle
  middle: catasto.git(\"https://example.com/new-middle.git\", rev: v2, path: subdir)
  // comment above last
  last: catasto.git(\"https://example.com/new-last.git\", rev: v3)
)

\"a.tmt\": catasto.upstream(middle, path: \"a.tmt\")
"
    );
    assert!(Manifest::parse(&replaced_last).is_ok());
}

#[test]
fn add_or_replace_upstream_oneline_block() {
    let manifest = "::kind(catasto, version: \"0.1.0\")\n::upstream(a: catasto.git(\"https://x/a.git\", rev: main), b: catasto.git(\"https://x/b.git\", rev: main))\n";
    let new_b = UpstreamText {
        git: "https://x/b2.git".into(),
        rev: "v2".into(),
        path: None,
    };

    let (replaced, outcome) = add_or_replace_upstream(manifest, "b", &new_b, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced,
        "::kind(catasto, version: \"0.1.0\")\n::upstream(a: catasto.git(\"https://x/a.git\", rev: main), b: catasto.git(\"https://x/b2.git\", rev: v2))\n"
    );
    assert!(Manifest::parse(&replaced).is_ok());

    let (unchanged, outcome) = add_or_replace_upstream(&replaced, "b", &new_b, true).unwrap();
    assert_eq!(outcome, AddOutcome::Unchanged);
    assert_eq!(unchanged, replaced);
}

#[test]
fn adds_and_replaces_submodule_entry() {
    let sub = SourceText::Git {
        git: "https://example.com/sisho.git".into(),
        rev: "main".into(),
        path: Some("crates/sisho".into()),
        keep_symlink: false,
        submodule: true,
    };
    let text = add_entry("", "tools/sisho", &sub).unwrap();
    assert_eq!(
        text,
        "::kind(catasto, version: \"0.1.0\")\n\n\"tools/sisho\": (\n  catasto.git(\"https://example.com/sisho.git\", rev: main, path: crates/sisho)\n  submodule: true\n)\n"
    );
    assert!(Manifest::parse(&text).is_ok());

    let plain_dir = SourceText::Git {
        git: "https://example.com/sisho.git".into(),
        rev: "v1".into(),
        path: None,
        keep_symlink: false,
        submodule: false,
    };
    let (replaced, outcome) = add_or_replace_entry(&text, "tools/sisho", &plain_dir, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        replaced,
        "::kind(catasto, version: \"0.1.0\")\n\n\"tools/sisho\": catasto.git(\"https://example.com/sisho.git\", rev: v1)\n"
    );
    assert!(Manifest::parse(&replaced).is_ok());

    // Replacing a bare entry with keep_symlink wraps it in a tuple, and replacing back unwraps it
    let keep_link = SourceText::Git {
        git: "https://example.com/sisho.git".into(),
        rev: "v1".into(),
        path: Some("link".into()),
        keep_symlink: true,
        submodule: false,
    };
    let (with_link, outcome) =
        add_or_replace_entry(&replaced, "tools/sisho", &keep_link, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(
        with_link,
        "::kind(catasto, version: \"0.1.0\")\n\n\"tools/sisho\": (\n  catasto.git(\"https://example.com/sisho.git\", rev: v1, path: link)\n  symlink: keep\n)\n"
    );
    assert!(Manifest::parse(&with_link).is_ok());

    let (back_to_plain, outcome) =
        add_or_replace_entry(&with_link, "tools/sisho", &plain_dir, true).unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert_eq!(back_to_plain, replaced);
}

#[test]
fn edits_preserve_zone_declarations_intact() {
    let base = "\
// Workspace manifest
::kind(catasto, version: \"0.1.0\")
::zone(
  \"crates/<?kebab(crate)>/src\": (
    // keep lib.rs
    require: (\"lib.rs\")
    allow: (\"<?snake>.rs\", \"mod.rs\")
    deny: (\"<?>.bak\")
    ignore: (\"generated\")
  )
)

\"a.tmt\": catasto.local(\"../a.tmt\")
";

    let zone_block = "\
::zone(
  \"crates/<?kebab(crate)>/src\": (
    // keep lib.rs
    require: (\"lib.rs\")
    allow: (\"<?snake>.rs\", \"mod.rs\")
    deny: (\"<?>.bak\")
    ignore: (\"generated\")
  )
)";

    // 1. add_entry preserves ::zone
    let added = add_entry(
        base,
        "b.tmt",
        &SourceText::Local {
            path: "../b.tmt".into(),
        },
    )
    .unwrap();
    assert!(added.contains(zone_block), "{added}");
    assert_eq!(Manifest::parse(&added).unwrap().zones.len(), 1);

    // 2. add_upstream and add_or_replace_upstream preserve ::zone
    let with_upstream = add_upstream(
        &added,
        "shared",
        &UpstreamText {
            git: "https://example.com/s.git".into(),
            rev: "main".into(),
            path: None,
        },
    )
    .unwrap();
    assert!(with_upstream.contains(zone_block), "{with_upstream}");
    assert_eq!(Manifest::parse(&with_upstream).unwrap().zones.len(), 1);

    // 3. remove_entry preserves ::zone
    let removed_entry = remove_entry(&with_upstream, "a.tmt").unwrap();
    assert!(removed_entry.contains(zone_block), "{removed_entry}");
    assert_eq!(Manifest::parse(&removed_entry).unwrap().zones.len(), 1);

    // 4. remove_upstream preserves ::zone
    let removed_upstream = remove_upstream(&removed_entry, "shared").unwrap();
    assert!(removed_upstream.contains(zone_block), "{removed_upstream}");
    assert_eq!(Manifest::parse(&removed_upstream).unwrap().zones.len(), 1);

    // 5. Adding first entry to a zone-only manifest inserts ::kind and keeps ::zone
    let zone_only = "::zone(\".\": (require: \"README.md\"))\n";
    let first_entry = add_entry(
        zone_only,
        "a.tmt",
        &SourceText::Local {
            path: "../a.tmt".into(),
        },
    )
    .unwrap();
    assert!(
        first_entry.contains("::kind(catasto, version: \"0.1.0\")"),
        "{first_entry}"
    );
    assert!(
        first_entry.contains("::zone(\".\": (require: \"README.md\"))"),
        "{first_entry}"
    );
    let parsed = Manifest::parse(&first_entry).unwrap();
    assert_eq!(parsed.zones.len(), 1);
    assert_eq!(parsed.managed.len(), 1);
}

#[test]
fn add_inserts_into_longest_strict_prefix_scope_and_root_when_unmatched() {
    let base = "\
::kind(catasto, version: \"0.1.0\")

\"tmtroot/\" {
  \"dev/\" {
    \"a.tmt\": catasto.local(\"../a.tmt\")
  }
}
";

    // Matches deepest nested scope "tmtroot/" + "dev/"
    let with_dev = add_entry(
        base,
        "tmtroot/dev/b.tmt",
        &SourceText::Local {
            path: "../b.tmt".into(),
        },
    )
    .unwrap();
    assert!(
        with_dev.contains(
            "\"tmtroot/\" {\n  \"dev/\" {\n    \"a.tmt\": catasto.local(\"../a.tmt\")\n    \"b.tmt\": catasto.local(../b.tmt)\n  }\n}"
        ),
        "{with_dev}"
    );
    let parsed = Manifest::parse(&with_dev).unwrap();
    assert_eq!(parsed.managed.len(), 2);
    assert_eq!(parsed.managed[1].path.to_str(), Some("tmtroot/dev/b.tmt"));

    // Matches outer scope "tmtroot/" only
    let with_root_sub = add_entry(
        &with_dev,
        "tmtroot/schema/c.tmt",
        &SourceText::Local {
            path: "../c.tmt".into(),
        },
    )
    .unwrap();
    assert!(
        with_root_sub.contains("  \"schema/c.tmt\": catasto.local(../c.tmt)\n}"),
        "{with_root_sub}"
    );
    let parsed = Manifest::parse(&with_root_sub).unwrap();
    assert_eq!(parsed.managed.len(), 3);
    assert_eq!(
        parsed.managed[2].path.to_str(),
        Some("tmtroot/schema/c.tmt")
    );

    // No matching scope -> inserted at root
    let with_unmatched = add_entry(
        &with_root_sub,
        "README.md",
        &SourceText::Local {
            path: "../README.md".into(),
        },
    )
    .unwrap();
    assert!(
        with_unmatched.ends_with("\"README.md\": catasto.local(../README.md)\n"),
        "{with_unmatched}"
    );
    let parsed = Manifest::parse(&with_unmatched).unwrap();
    assert_eq!(parsed.managed.len(), 4);
    assert_eq!(parsed.managed[3].path.to_str(), Some("README.md"));
}

#[test]
fn nested_scope_and_quoted_dotted_path_replace_and_remove_with_pruning() {
    let base = "\
::kind(catasto, version: \"0.1.0\")

\"tmtroot/\" {
  \"dev/\" {
    \"a.tmt\": (catasto.local(\"../old.tmt\"), executable: true)
  }
  \"commented/\" {
    // keep this scope around
    \"b.tmt\": catasto.local(\"../b.tmt\")
  }
}
\"path1\".\"path2/\".\"file.ext\": catasto.local(\"../file.ext\")
";

    // Duplicate detection across nested scope and quoted dotted path
    assert!(
        add_entry(
            base,
            "tmtroot/dev/a.tmt",
            &SourceText::Local { path: "x".into() }
        )
        .is_err()
    );
    assert!(
        add_entry(
            base,
            "path1path2/file.ext",
            &SourceText::Local { path: "x".into() }
        )
        .is_err()
    );

    // Force-replace in place inside nested scope preserves executable: true
    let (replaced, outcome) = add_or_replace_entry(
        base,
        "tmtroot/dev/a.tmt",
        &SourceText::Local {
            path: "../new.tmt".into(),
        },
        true,
    )
    .unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert!(
        replaced.contains("\"a.tmt\": (catasto.local(../new.tmt), executable: true)"),
        "{replaced}"
    );
    assert!(Manifest::parse(&replaced).is_ok());

    // Removing the only entry in "dev/" prunes the empty uncommented "dev/" scope
    let pruned = remove_entry(&replaced, "tmtroot/dev/a.tmt").unwrap();
    assert!(!pruned.contains("\"dev/\""), "{pruned}");
    assert!(pruned.contains("\"commented/\""), "{pruned}");
    assert!(Manifest::parse(&pruned).is_ok());

    // Removing the only entry in "commented/" keeps the commented scope and still parses!
    let kept_commented = remove_entry(&pruned, "tmtroot/commented/b.tmt").unwrap();
    assert!(kept_commented.contains("// keep this scope around"), "{kept_commented}");
    assert!(kept_commented.contains("\"commented/\""), "{kept_commented}");
    let parsed = Manifest::parse(&kept_commented).unwrap();
    assert_eq!(parsed.managed.len(), 1);
    assert_eq!(parsed.managed[0].path.to_str(), Some("path1path2/file.ext"));

    // Removing quoted dotted path entry
    let empty_body = remove_entry(&kept_commented, "path1path2/file.ext").unwrap();
    assert!(!empty_body.contains("file.ext"), "{empty_body}");
    assert!(Manifest::parse(&empty_body).unwrap().managed.is_empty());
}

#[test]
fn nested_upstream_add_replace_and_remove() {
    let base = "\
::kind(catasto, version: \"0.1.0\")
::upstream(
  \"org/\" {
    core: catasto.git(\"https://example.com/core.git\", rev: v1)
  }
)

\"a.tmt\": catasto.upstream(\"org/core\", path: \"a.tmt\")
";

    // Longest-prefix insert into "org/" scope
    let added = add_upstream(
        base,
        "org/extra",
        &UpstreamText {
            git: "https://example.com/extra.git".into(),
            rev: "main".into(),
            path: None,
        },
    )
    .unwrap();
    assert!(
        added.contains(
            "  \"org/\" {\n    core: catasto.git(\"https://example.com/core.git\", rev: v1)\n    extra: catasto.git(\"https://example.com/extra.git\", rev: main)\n  }"
        ),
        "{added}"
    );
    assert!(Manifest::parse(&added).is_ok());

    // Force-replace nested upstream in place
    let (replaced, outcome) = add_or_replace_upstream(
        &added,
        "org/core",
        &UpstreamText {
            git: "https://example.com/core.git".into(),
            rev: "v2".into(),
            path: Some("sub".into()),
        },
        true,
    )
    .unwrap();
    assert_eq!(outcome, AddOutcome::Replaced);
    assert!(
        replaced.contains("core: catasto.git(\"https://example.com/core.git\", rev: v2, path: sub)"),
        "{replaced}"
    );
    assert!(Manifest::parse(&replaced).is_ok());

    // Remove both nested upstreams -> empty "org/" scope pruned and empty ::upstream(...) deleted
    let after_one = remove_upstream(&replaced, "org/extra").unwrap();
    assert!(!after_one.contains("extra"), "{after_one}");
    assert!(after_one.contains("core:"), "{after_one}");

    let after_all = remove_upstream(&after_one, "org/core").unwrap();
    assert!(!after_all.contains("::upstream"), "{after_all}");
}

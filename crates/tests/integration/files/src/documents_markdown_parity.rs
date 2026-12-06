use loro::{ExportMode, LoroDoc};
use systemprompt_drive::collab::LiveReplica;
use systemprompt_drive::collab::markdown::write;
use systemprompt_files::documents::engine::loro::{rich, write_model};
use systemprompt_files::documents::model::markdown::{degrade, import, materialise};
use systemprompt_files::documents::model::{Block, BlockKind, Mark, MarkKind, RichText};

const FIXTURES: &[&str] = &[
    "# Title\n\nPlain *em* and **strong** and ~~gone~~ and `code` text.\n",
    "- one\n- two\n  - nested\n\n1. first\n2. second\n\n- [ ] open\n- [x] done\n",
    "```rust\nfn main() {}\n```\n\n> quoted\n> more\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\n| x \\| y | **z** |\n",
    "Under_score and star* and [brackets] and back\\\\slash and ~tilde\n",
    "[site](https://example.com) and <u>under</u> and ***both***\n",
    "> [!WARNING]\n> careful\n\n> [!TIP]\n> try\n",
    "![alt text](blob-1 \"A \\\"caption\\\"\")\n\n![bare](blob-2)\n",
    "line one  \nline two\n",
    "a\n\n---\n\nb\n",
    "#### deep heading\n\n###### deepest\n",
    "Text.\n\n[^1]: The note.\n",
    "naïve 東京 🙂 and **naïve 東京 🙂**\n",
    "<div>raw</div>\n\n# After\n\nText.\n\n<p>end</p>\n",
];

fn live_markdown(model: &RichText) -> String {
    let doc = LoroDoc::new();
    rich::configure(&doc);
    doc.set_peer_id(1).expect("seed peer");
    write_model(&doc, model).expect("write model");
    doc.commit();
    let snapshot = doc.export(ExportMode::Snapshot).expect("snapshot");
    let replica = LiveReplica::open(&snapshot, 2).expect("open replica");
    write(&replica.read_document()).expect("drive writes the document")
}

fn core_markdown(model: &RichText) -> String {
    let (degraded, _) = degrade(model);
    materialise(&degraded).expect("core writes the document")
}

#[test]
fn drive_writes_every_fixture_as_core_checkpoints_it() {
    for fixture in FIXTURES {
        let model = import(fixture);
        assert_eq!(
            live_markdown(&model),
            core_markdown(&model),
            "fixture {fixture:?}"
        );
    }
}

#[test]
fn drive_degrades_what_markdown_cannot_hold_as_core_does() {
    let mut coloured = Block::new("b1", BlockKind::Paragraph, "ab");
    coloured.marks = vec![
        Mark {
            start: 0,
            end: 1,
            kind: MarkKind::Color {
                value: "#ff0000".to_owned(),
            },
        },
        Mark {
            start: 0,
            end: 2,
            kind: MarkKind::Bold,
        },
    ];
    let model = RichText::of(vec![
        coloured,
        Block::new("b2", BlockKind::PageBreak, ""),
        Block::new("b3", BlockKind::Paragraph, "after"),
    ]);
    let live = live_markdown(&model);
    assert_eq!(live, core_markdown(&model));
    assert_eq!(live, "**ab**\n\n---\n\nafter\n");
}

#[test]
fn a_crlf_inside_a_block_is_written_as_core_writes_it() {
    let model = RichText::of(vec![
        Block::new("b1", BlockKind::Paragraph, "xa\r\nb"),
        Block::new("b2", BlockKind::Quote, "one\r\ntwo"),
    ]);
    assert_eq!(live_markdown(&model), core_markdown(&model));
}

#[test]
fn an_empty_document_writes_nothing_in_both() {
    let model = RichText::default();
    assert_eq!(live_markdown(&model), "");
    assert_eq!(core_markdown(&model), "");
}

use systemprompt_files::documents::codecs::{MODEL_BLOCKS_ATTR, MarkdownCodec};
use systemprompt_files::documents::model::BlockKind;
use systemprompt_files::documents::model::markdown::{import, import_spans, materialise};
use systemprompt_provider_contracts::documents::{DocumentCodec, NodeKind};

fn raw(source: &str) -> BlockKind {
    BlockKind::Raw {
        source: source.to_owned(),
    }
}

fn shape(markdown: &str) -> Vec<(String, BlockKind, String)> {
    import(markdown)
        .blocks
        .into_iter()
        .map(|block| (block.id, block.kind, block.text))
        .collect()
}

fn entry(id: &str, kind: BlockKind, text: &str) -> (String, BlockKind, String) {
    (id.to_owned(), kind, text.to_owned())
}

fn assert_round_trips(markdown: &str) {
    assert_eq!(
        materialise(&import(markdown)).expect("materialise"),
        markdown,
        "the import and write of {markdown:?} is byte-stable"
    );
}

#[test]
fn an_html_block_before_a_heading_is_its_own_raw_block() {
    let markdown = "<script>alert(1)</script>\n\n# Plan\n";
    assert_eq!(
        shape(markdown),
        vec![
            entry("b1", raw("<script>alert(1)</script>"), ""),
            entry("b2", BlockKind::Heading { level: 1 }, "Plan"),
        ]
    );
    assert_round_trips(markdown);
}

#[test]
fn an_html_block_before_a_paragraph_leaves_the_paragraph_text_alone() {
    let markdown = "<div>note</div>\n\nText here.\n";
    assert_eq!(
        shape(markdown),
        vec![
            entry("b1", raw("<div>note</div>"), ""),
            entry("b2", BlockKind::Paragraph, "Text here."),
        ]
    );
    assert_round_trips(markdown);
}

#[test]
fn an_html_block_between_two_paragraphs_splits_them() {
    let markdown = "One.\n\n<div>x</div>\n\nTwo.\n";
    assert_eq!(
        shape(markdown),
        vec![
            entry("b1", BlockKind::Paragraph, "One."),
            entry("b2", raw("<div>x</div>"), ""),
            entry("b3", BlockKind::Paragraph, "Two."),
        ]
    );
    assert_round_trips(markdown);
}

#[test]
fn an_html_block_at_the_end_of_the_document_is_kept() {
    let markdown = "Text.\n\n<div>end</div>\n";
    assert_eq!(
        shape(markdown),
        vec![
            entry("b1", BlockKind::Paragraph, "Text."),
            entry("b2", raw("<div>end</div>"), ""),
        ]
    );
    assert_round_trips(markdown);
}

#[test]
fn two_html_blocks_in_a_row_are_two_raw_blocks() {
    let markdown = "<div>a</div>\n\n<div>b</div>\n\n# Heading\n";
    assert_eq!(
        shape(markdown),
        vec![
            entry("b1", raw("<div>a</div>"), ""),
            entry("b2", raw("<div>b</div>"), ""),
            entry("b3", BlockKind::Heading { level: 1 }, "Heading"),
        ]
    );
    assert_round_trips(markdown);
}

#[test]
fn an_html_block_in_a_quote_is_a_quote_block_of_its_own() {
    let shaped = shape("> <div>q</div>\n\nAfter.\n");
    assert_eq!(
        shaped,
        vec![
            entry("b1", BlockKind::Quote, "<div>q</div>"),
            entry("b2", BlockKind::Paragraph, "After."),
        ]
    );
}

#[test]
fn each_block_after_an_html_block_spans_only_its_own_source() {
    let markdown = "<div>a</div>\n\n# Plan\n\nBody.\n";
    let (model, spans) = import_spans(markdown);
    assert_eq!(model.blocks.len(), spans.len());
    let sources: Vec<&str> = spans
        .iter()
        .map(|span| markdown[span.clone()].trim_end())
        .collect();
    assert_eq!(sources, vec!["<div>a</div>", "# Plan", "Body."]);
}

#[test]
fn the_outline_after_an_html_block_reads_the_heading_and_its_lines() {
    let markdown = "<script>alert(1)</script>\n\n# Plan\n";
    let projection = MarkdownCodec.project(markdown.as_bytes()).expect("project");
    let heading = projection
        .nodes()
        .find(|node| node.kind == NodeKind::Heading { level: 1 })
        .expect("the heading is outlined");
    assert_eq!(heading.text.as_deref(), Some("Plan"));
    assert_eq!(heading.attrs.get("lines").map(String::as_str), Some("3-3"));
    let outline = projection
        .root
        .iter()
        .find(|node| node.attrs.contains_key(MODEL_BLOCKS_ATTR))
        .expect("the block outline");
    assert!(
        outline
            .children
            .iter()
            .filter_map(|node| node.text.as_deref())
            .all(|text| !text.contains("<script>")),
        "no outline block carries the HTML block as its text"
    );
}

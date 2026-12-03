use loro::{ExportMode, LoroDoc};
use systemprompt_files::documents::codecs::docx::{blank_docx, import_rich, materialise_rich};
use systemprompt_files::documents::engine::loro::{edit, rich, seed_rich};
use systemprompt_files::documents::model::{
    Block, BlockKind, EditLevel, Limits, Mark, MarkKind, RichText, html, markdown, mentions,
    new_mentions, validate,
};
use systemprompt_identifiers::{AgentName, UserId};
use systemprompt_models::documents::MentionSubject;

fn ada() -> MentionSubject {
    MentionSubject::User {
        user_id: UserId::new("user-ada"),
    }
}

fn scout() -> MentionSubject {
    MentionSubject::Agent {
        agent: AgentName::new("scout"),
    }
}

fn mentioned(text: &str, start: usize, end: usize, subject: &MentionSubject) -> RichText {
    let mut block = Block::new("b0".to_owned(), BlockKind::Paragraph, text.to_owned());
    block.marks = vec![Mark {
        start,
        end,
        kind: MarkKind::mention(subject),
    }];
    RichText::of(vec![block])
}

fn subjects(model: &RichText) -> Vec<(MentionSubject, String)> {
    mentions(model)
        .into_iter()
        .map(|m| (m.subject, m.text))
        .collect()
}

#[test]
fn a_subject_token_round_trips_and_rejects_garbage() {
    for subject in [ada(), scout()] {
        assert_eq!(
            MentionSubject::parse(&subject.token()).expect("parse"),
            subject
        );
    }
    assert_eq!(ada().token(), "user:user-ada");
    assert_eq!(scout().token(), "agent:scout");
    for bad in ["", "user:", "team:x", "agent:has space", "agent:unknown"] {
        assert!(MentionSubject::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn the_mark_keeps_its_subject_and_validates() {
    let kind = MarkKind::mention(&ada());
    assert_eq!(kind.key(), "mention");
    assert_eq!(
        MarkKind::from_key("mention", kind.value()),
        Some(kind.clone())
    );
    assert_eq!(
        kind.mention_subject().expect("mention").expect("valid"),
        ada()
    );
    assert!(MarkKind::Bold.mention_subject().is_none());
    let before = RichText::default();
    let good = mentioned("hi @Ada", 3, 7, &ada());
    assert!(validate(&before, &good, EditLevel::Edit, &Limits::default()).is_ok());
    let mut bad = good.clone();
    bad.blocks[0].marks[0].kind = MarkKind::Mention {
        subject: "nobody".to_owned(),
    };
    assert!(validate(&before, &bad, EditLevel::Edit, &Limits::default()).is_err());
}

#[test]
fn applying_in_loro_reads_back_and_removes() {
    let doc = seed_rich(&RichText::of(vec![Block::new(
        "b0".to_owned(),
        BlockKind::Paragraph,
        "hi ".to_owned(),
    )]))
    .expect("seed");
    let range = edit::insert_mention(&doc, "b0", 3, &scout(), "@Scout").expect("insert");
    doc.commit();
    assert_eq!(range, 3..9);
    let model = rich::read(&doc).expect("read");
    assert_eq!(model.blocks[0].text, "hi @Scout");
    assert_eq!(subjects(&model), vec![(scout(), "@Scout".to_owned())]);
    edit::unmark(&doc, "b0", range, "mention").expect("unmark");
    doc.commit();
    assert!(mentions(&rich::read(&doc).expect("read")).is_empty());
}

fn replica(of: &LoroDoc, peer: u64) -> LoroDoc {
    let doc = LoroDoc::new();
    rich::configure(&doc);
    doc.set_peer_id(peer).expect("peer");
    doc.import(&of.export(ExportMode::Snapshot).expect("export"))
        .expect("import");
    doc
}

#[test]
fn concurrent_edits_around_a_mention_merge() {
    let base = seed_rich(&RichText::of(vec![Block::new(
        "b0".to_owned(),
        BlockKind::Paragraph,
        "see  now".to_owned(),
    )]))
    .expect("seed");
    let left = replica(&base, 1);
    let right = replica(&base, 2);
    edit::insert_mention(&left, "b0", 4, &ada(), "@Ada").expect("mention");
    left.commit();
    edit::insert_text(&right, "b0", 0, "Please ").expect("before");
    edit::insert_text(&right, "b0", 15, "!").expect("after");
    right.commit();
    left.import(&right.export(ExportMode::all_updates()).expect("export"))
        .expect("merge right");
    right
        .import(&left.export(ExportMode::all_updates()).expect("export"))
        .expect("merge left");
    let merged = rich::read(&left).expect("read");
    assert_eq!(merged, rich::read(&right).expect("read"));
    assert_eq!(merged.blocks[0].text, "Please see @Ada now!");
    assert_eq!(subjects(&merged), vec![(ada(), "@Ada".to_owned())]);
}

#[test]
fn markdown_round_trips_a_mention_as_a_link() {
    let model = mentioned("hi @Ada", 3, 7, &ada());
    let text = markdown::materialise(&model).expect("markdown");
    assert_eq!(text.trim_end(), "hi [@Ada](mention:user:user-ada)");
    assert_eq!(subjects(&markdown::import(&text)), subjects(&model));
    let link = markdown::import("[x](https://example.com)");
    assert!(mentions(&link).is_empty());
}

#[test]
fn html_round_trips_a_mention_span() {
    let model = mentioned("hi @Scout", 3, 9, &scout());
    let body = html::materialise(&model);
    assert!(body.contains("data-mention=\"agent:scout\""));
    assert_eq!(subjects(&html::import(&body)), subjects(&model));
}

#[test]
fn docx_round_trips_a_mention_content_control() {
    let model = mentioned("hi @Ada", 3, 7, &ada());
    let bytes = materialise_rich(&blank_docx().expect("blank"), &model).expect("write");
    let back = import_rich(&bytes).expect("read");
    let block = back
        .blocks
        .iter()
        .find(|block| block.text == "hi @Ada")
        .expect("paragraph");
    assert_eq!(
        block.marks,
        vec![Mark {
            start: 3,
            end: 7,
            kind: MarkKind::mention(&ada()),
        }]
    );
}

#[test]
fn plain_text_carries_the_display_text() {
    let model = mentioned("hi @Ada", 3, 7, &ada());
    assert_eq!(model.blocks[0].text, "hi @Ada");
}

#[test]
fn a_landing_reports_only_new_mentions() {
    let base = mentioned("hi @Ada", 3, 7, &ada());
    let mut landed = base.clone();
    let mut second = Block::new(
        "b1".to_owned(),
        BlockKind::Paragraph,
        "@Ada and @Scout and @Scout".to_owned(),
    );
    second.marks = vec![
        Mark {
            start: 0,
            end: 4,
            kind: MarkKind::mention(&ada()),
        },
        Mark {
            start: 9,
            end: 15,
            kind: MarkKind::mention(&scout()),
        },
        Mark {
            start: 20,
            end: 26,
            kind: MarkKind::mention(&scout()),
        },
    ];
    landed.blocks.push(second);
    let fresh = new_mentions(&base, &landed);
    assert_eq!(fresh.len(), 1);
    assert_eq!(fresh[0].subject, scout());
    assert_eq!(fresh[0].block_id, "b1");
    assert_eq!(fresh[0].text, "@Scout");
    assert!(new_mentions(&landed, &landed).is_empty());
}

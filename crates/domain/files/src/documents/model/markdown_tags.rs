//! The Markdown constructs that map one to one onto the model.
//!
//! They are heading levels, GitHub alert kinds as callout tones, the inline
//! HTML tags read and written as marks, a link's destination as a link or
//! mention mark, and the events that open a root block's source span.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use pulldown_cmark::{BlockQuoteKind, Event, HeadingLevel, Tag};

use super::inline::InlineBuf;
use super::layout::CalloutTone;
use super::rich_text::MarkKind;

pub(super) const INLINE_TAGS: [(&str, &str); 3] = [
    ("u", "underline"),
    ("sup", "superscript"),
    ("sub", "subscript"),
];

pub(super) const fn opens_block(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Rule
            | Event::Start(
                Tag::Heading { .. }
                    | Tag::Paragraph
                    | Tag::CodeBlock(_)
                    | Tag::BlockQuote(_)
                    | Tag::Item
                    | Tag::List(_)
                    | Tag::Table(_)
                    | Tag::Image { .. }
                    | Tag::FootnoteDefinition(_)
                    | Tag::HtmlBlock
            )
    )
}

pub(super) fn inline_html(inline: &mut InlineBuf, html: &str) {
    let tag = html.trim().trim_start_matches('<').trim_end_matches('>');
    let (closing, name) = tag
        .strip_prefix('/')
        .map_or((false, tag), |name| (true, name));
    match INLINE_TAGS.iter().find(|(html, _)| *html == name) {
        Some((_, key)) if closing => inline.close_key(key),
        Some((_, key)) => {
            if let Some(kind) = MarkKind::from_key(key, "") {
                inline.open(kind);
            }
        },
        None => inline.push(html),
    }
}

pub(super) const fn tone(kind: BlockQuoteKind) -> CalloutTone {
    match kind {
        BlockQuoteKind::Note => CalloutTone::Note,
        BlockQuoteKind::Tip => CalloutTone::Success,
        BlockQuoteKind::Important => CalloutTone::Info,
        BlockQuoteKind::Warning => CalloutTone::Warning,
        BlockQuoteKind::Caution => CalloutTone::Danger,
    }
}

pub(super) const fn heading(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

pub(super) fn link_mark(dest: &str) -> MarkKind {
    let mention = dest
        .strip_prefix(super::inline::MENTION_SCHEME)
        .map(|subject| MarkKind::Mention {
            subject: subject.to_owned(),
        })
        .filter(|kind| kind.mention_subject().is_some_and(|parsed| parsed.is_ok()));
    mention.unwrap_or_else(|| MarkKind::Link {
        href: dest.to_owned(),
    })
}

//! The path templates of a restricted role's list: compiled at boot, matched
//! against a request path that has one reading.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

/// What is wrong with a path template.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PathTemplateFault {
    #[error("it does not start with /")]
    NotAbsolute,
    #[error("it has an empty segment or a trailing slash")]
    EmptySegment,
    #[error("a {{*name}} segment is not the last one")]
    RestNotLast,
    #[error("a parameter is not {{name}} or {{*name}} filling its whole segment")]
    BadParameter,
    #[error("a literal segment holds a character no request path is matched on")]
    BadLiteral,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TemplateSegment {
    Literal(String),
    Parameter,
    Rest,
}

pub(super) fn compile_template(path: &str) -> Result<Vec<TemplateSegment>, PathTemplateFault> {
    let body = path
        .strip_prefix('/')
        .ok_or(PathTemplateFault::NotAbsolute)?;
    let parts: Vec<&str> = body.split('/').collect();
    let last = parts.len() - 1;
    parts
        .iter()
        .enumerate()
        .map(|(index, part)| compile_segment(part, index == last))
        .collect()
}

fn compile_segment(part: &str, last: bool) -> Result<TemplateSegment, PathTemplateFault> {
    if part.is_empty() {
        return Err(PathTemplateFault::EmptySegment);
    }
    if !part.contains(['{', '}']) {
        return if is_plain_segment(part) && !part.contains(['%', '*', '?', '#', ' ']) {
            Ok(TemplateSegment::Literal(part.to_owned()))
        } else {
            Err(PathTemplateFault::BadLiteral)
        };
    }
    let name = part
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
        .ok_or(PathTemplateFault::BadParameter)?;
    let (name, rest) = name
        .strip_prefix('*')
        .map_or((name, false), |name| (name, true));
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(PathTemplateFault::BadParameter);
    }
    match (rest, last) {
        (true, true) => Ok(TemplateSegment::Rest),
        (true, false) => Err(PathTemplateFault::RestNotLast),
        (false, _) => Ok(TemplateSegment::Parameter),
    }
}

pub(super) fn matches_template(
    template: &[TemplateSegment],
    presented: &[&str],
    matched: Option<&[&str]>,
) -> bool {
    for (index, wanted) in template.iter().enumerate() {
        let Some(segment) = presented.get(index) else {
            return false;
        };
        let literal_in_route = matched
            .and_then(|route| route.get(index))
            .is_some_and(|part| !part.starts_with('{'));
        let fits = match wanted {
            TemplateSegment::Rest => return true,
            TemplateSegment::Parameter => !literal_in_route,
            TemplateSegment::Literal(literal) => literal == segment,
        };
        if !fits {
            return false;
        }
    }
    template.len() == presented.len()
}

pub(super) fn segments(path: &str) -> Option<Vec<&str>> {
    let parts: Vec<&str> = path.strip_prefix('/')?.split('/').collect();
    parts
        .iter()
        .all(|part| is_plain_segment(part))
        .then_some(parts)
}

fn is_plain_segment(segment: &str) -> bool {
    let Some(decoded) = percent_decoded(segment) else {
        return false;
    };
    !decoded.is_empty()
        && decoded != b"."
        && decoded != b".."
        && std::str::from_utf8(&decoded).is_ok()
        && !decoded
            .iter()
            .any(|byte| matches!(byte, b'/' | b'\\' | b';' | b'%') || byte.is_ascii_control())
}

fn percent_decoded(segment: &str) -> Option<Vec<u8>> {
    let mut bytes = segment.bytes();
    let mut decoded = Vec::with_capacity(segment.len());
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            decoded.push(byte);
            continue;
        }
        let high = char::from(bytes.next()?).to_digit(16)?;
        let low = char::from(bytes.next()?).to_digit(16)?;
        decoded.push(u8::try_from(high * 16 + low).ok()?);
    }
    Some(decoded)
}

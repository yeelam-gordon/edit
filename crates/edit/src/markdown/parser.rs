// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

use super::{Block, InlineSpan, InlineStyle, push_span};

pub fn parse(source: &str) -> Vec<Block> {
    let lines: Vec<_> = source.lines().collect();
    let mut blocks = Vec::new();
    let mut paragraph = String::new();
    let mut index = 0;

    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        let trimmed_start = line.trim_start();

        if trimmed.is_empty() {
            flush_paragraph(&mut blocks, &mut paragraph);
            index += 1;
            continue;
        }

        if indented_code(line).is_some() {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Code(consume_indented_code(&lines, &mut index)));
            continue;
        }

        if let Some((fence, count)) = fence_start(trimmed_start) {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut code = Vec::new();
            index += 1;

            while index < lines.len() {
                let line = lines[index];
                if fence_end(line.trim_start(), fence, count) {
                    index += 1;
                    break;
                }
                code.push(line.to_string());
                index += 1;
            }

            blocks.push(Block::Code(code));
            continue;
        }

        if let Some((level, text)) = heading(trimmed_start) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Heading {
                level,
                spans: parse_inline_styled(text, InlineStyle::BOLD),
            });
        } else if horizontal_rule(trimmed_start) {
            flush_paragraph(&mut blocks, &mut paragraph);
            blocks.push(Block::Rule);
        } else if let Some((marker, text)) = list_item(trimmed_start) {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut content = text.to_string();
            index += 1;

            while index < lines.len() {
                let continuation = lines[index];
                let continuation_trimmed = continuation.trim();
                if continuation_trimmed.is_empty() || list_item(continuation.trim_start()).is_some()
                {
                    break;
                }

                let indented = continuation.len() != continuation.trim_start().len();
                if !indented && starts_block(continuation) {
                    break;
                }

                append_flowing_text(&mut content, continuation_trimmed);
                index += 1;
            }

            blocks.push(Block::ListItem { marker, spans: parse_inline(&content) });
            continue;
        } else if trimmed_start.starts_with('>') {
            flush_paragraph(&mut blocks, &mut paragraph);
            let mut quote = String::new();

            while index < lines.len() {
                let Some(text) = quote_text(lines[index]) else {
                    break;
                };
                let text = text.trim();
                if text.is_empty() {
                    if !quote.is_empty() {
                        blocks.push(Block::Quote(parse_inline_styled(&quote, InlineStyle::ITALIC)));
                        quote.clear();
                    }
                } else {
                    append_flowing_text(&mut quote, text);
                }
                index += 1;
            }

            if !quote.is_empty() {
                blocks.push(Block::Quote(parse_inline_styled(&quote, InlineStyle::ITALIC)));
            }
            continue;
        } else {
            append_flowing_text(&mut paragraph, trimmed);
        }

        index += 1;
    }

    flush_paragraph(&mut blocks, &mut paragraph);
    blocks
}

fn append_flowing_text(text: &mut String, continuation: &str) {
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(continuation);
}

fn flush_paragraph(blocks: &mut Vec<Block>, paragraph: &mut String) {
    if paragraph.is_empty() {
        return;
    }

    blocks.push(Block::Paragraph(parse_inline(paragraph)));
    paragraph.clear();
}

fn consume_indented_code(lines: &[&str], index: &mut usize) -> Vec<String> {
    let mut code = Vec::new();
    let mut blank_lines = 0;

    while *index < lines.len() {
        let line = lines[*index];
        if let Some(text) = indented_code(line) {
            code.extend((0..blank_lines).map(|_| String::new()));
            blank_lines = 0;
            code.push(text.to_string());
            *index += 1;
        } else if line.trim().is_empty() {
            blank_lines += 1;
            *index += 1;
        } else {
            break;
        }
    }

    code
}

fn indented_code(line: &str) -> Option<&str> {
    line.strip_prefix('\t').or_else(|| line.strip_prefix("    "))
}

fn quote_text(line: &str) -> Option<&str> {
    let text = line.trim_start().strip_prefix('>')?;
    Some(text.strip_prefix(' ').unwrap_or(text))
}

fn starts_block(line: &str) -> bool {
    let line = line.trim_start();
    fence_start(line).is_some()
        || heading(line).is_some()
        || horizontal_rule(line)
        || list_item(line).is_some()
        || line.starts_with('>')
}

fn fence_start(line: &str) -> Option<(char, usize)> {
    let fence = line.chars().next()?;
    if !matches!(fence, '`' | '~') {
        return None;
    }

    let count = line.chars().take_while(|&ch| ch == fence).count();
    (count >= 3).then_some((fence, count))
}

fn fence_end(line: &str, fence: char, count: usize) -> bool {
    let actual = line.chars().take_while(|&ch| ch == fence).count();
    actual >= count && line[actual..].trim().is_empty()
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|&byte| byte == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }

    let rest = &line[level..];
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }

    let mut text = rest.trim();
    if text.ends_with('#') {
        text = text.trim_end_matches('#').trim_end();
    }
    Some((level as u8, text))
}

fn horizontal_rule(line: &str) -> bool {
    let mut marker = None;
    let mut count = 0;

    for ch in line.chars().filter(|ch| !ch.is_whitespace()) {
        if !matches!(ch, '-' | '_' | '*') {
            return false;
        }
        if marker.is_some_and(|marker| marker != ch) {
            return false;
        }
        marker = Some(ch);
        count += 1;
    }

    count >= 3
}

fn list_item(line: &str) -> Option<(String, &str)> {
    let bytes = line.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'-' | b'*' | b'+') && bytes[1].is_ascii_whitespace()
    {
        return Some(("•".to_string(), line[2..].trim_start()));
    }

    let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if digits == 0 || digits + 1 >= bytes.len() {
        return None;
    }
    if !matches!(bytes[digits], b'.' | b')') || !bytes[digits + 1].is_ascii_whitespace() {
        return None;
    }

    Some((line[..=digits].to_string(), line[digits + 2..].trim_start()))
}

pub(super) fn parse_inline(text: &str) -> Vec<InlineSpan> {
    parse_inline_styled(text, InlineStyle::default())
}

// Markdown previews may contain untrusted input. Sixteen emphasis levels are well beyond
// realistic formatting needs while bounding recursive stack use and delimiter-search work.
const MAX_EMPHASIS_NESTING_DEPTH: usize = 16;

fn parse_inline_styled(text: &str, base_style: InlineStyle) -> Vec<InlineSpan> {
    let mut metrics = InlineSearchMetrics::default();
    parse_inline_styled_with_metrics(text, base_style, &mut metrics, 0)
}

struct BacktickSearch {
    max_run_from: Vec<usize>,
}

impl BacktickSearch {
    fn new(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut max_run_from = vec![0; bytes.len() + 1];
        let mut run = 0;

        for index in (0..bytes.len()).rev() {
            run = if bytes[index] == b'`' { run + 1 } else { 0 };
            max_run_from[index] = max_run_from[index + 1].max(run);
        }

        Self { max_run_from }
    }

    fn has_delimiter(&self, from: usize, count: usize) -> bool {
        self.max_run_from[from] >= count
    }
}

#[derive(Default)]
struct LinkSearch {
    delimiter: Option<usize>,
    delimiter_search_from: usize,
    delimiter_exhausted: bool,
    end: Option<(usize, LinkEnd)>,
}

#[derive(Clone, Copy)]
enum LinkEnd {
    Close(usize),
    NestedOpen,
    Missing,
}

struct LinkMatch {
    label_start: usize,
    label_end: usize,
    url_start: usize,
    url_end: usize,
}

impl LinkSearch {
    fn find(
        &mut self,
        text: &str,
        open: usize,
        metrics: &mut InlineSearchMetrics,
    ) -> Option<LinkMatch> {
        if matches!(self.end, Some((_, LinkEnd::Missing))) {
            return None;
        }

        let delimiter_min = open + 1;
        if self.delimiter.is_some_and(|delimiter| delimiter < delimiter_min) {
            self.delimiter = None;
            self.end = None;
        }

        let delimiter = if let Some(delimiter) = self.delimiter {
            delimiter
        } else {
            if self.delimiter_exhausted {
                return None;
            }

            let search_from = self.delimiter_search_from.max(delimiter_min);
            let remaining = &text[search_from..];
            let relative = remaining.find("](");
            metrics
                .record_delimiter_search(relative.map_or(remaining.len(), |relative| relative + 2));

            let Some(relative) = relative else {
                self.delimiter_exhausted = true;
                return None;
            };

            let delimiter = search_from + relative;
            self.delimiter = Some(delimiter);
            self.delimiter_search_from = delimiter + 2;
            delimiter
        };

        let end = if let Some((cached_delimiter, end)) = self.end
            && cached_delimiter == delimiter
        {
            end
        } else {
            let url_start = delimiter + 2;
            let remaining = &text.as_bytes()[url_start..];
            let relative = remaining.iter().position(|byte| matches!(byte, b')' | b'['));
            metrics
                .record_url_end_search(relative.map_or(remaining.len(), |relative| relative + 1));

            let end = match relative {
                Some(relative) if remaining[relative] == b')' => {
                    LinkEnd::Close(url_start + relative)
                }
                Some(_) => LinkEnd::NestedOpen,
                None => LinkEnd::Missing,
            };
            self.end = Some((delimiter, end));
            end
        };

        let LinkEnd::Close(url_end) = end else {
            return None;
        };

        Some(LinkMatch {
            label_start: open + 1,
            label_end: delimiter,
            url_start: delimiter + 2,
            url_end,
        })
    }
}

#[derive(Default)]
struct InlineSearchMetrics {
    #[cfg(test)]
    inline_iterations: usize,
    #[cfg(test)]
    code_opening_runs: usize,
    #[cfg(test)]
    code_delimiter_searches: usize,
    #[cfg(test)]
    code_delimiter_bytes: usize,
    #[cfg(test)]
    delimiter_searches: usize,
    #[cfg(test)]
    delimiter_bytes: usize,
    #[cfg(test)]
    url_end_searches: usize,
    #[cfg(test)]
    url_end_bytes: usize,
}

impl InlineSearchMetrics {
    #[cfg(test)]
    fn record_inline_iteration(&mut self) {
        self.inline_iterations += 1;
    }

    #[cfg(not(test))]
    fn record_inline_iteration(&mut self) {}

    #[cfg(test)]
    fn record_code_opening_run(&mut self) {
        self.code_opening_runs += 1;
    }

    #[cfg(not(test))]
    fn record_code_opening_run(&mut self) {}

    #[cfg(test)]
    fn record_code_delimiter_search(&mut self, bytes: usize) {
        self.code_delimiter_searches += 1;
        self.code_delimiter_bytes += bytes;
    }

    #[cfg(not(test))]
    fn record_code_delimiter_search(&mut self, _bytes: usize) {}

    #[cfg(test)]
    fn record_delimiter_search(&mut self, bytes: usize) {
        self.delimiter_searches += 1;
        self.delimiter_bytes += bytes;
    }

    #[cfg(not(test))]
    fn record_delimiter_search(&mut self, _bytes: usize) {}

    #[cfg(test)]
    fn record_url_end_search(&mut self, bytes: usize) {
        self.url_end_searches += 1;
        self.url_end_bytes += bytes;
    }

    #[cfg(not(test))]
    fn record_url_end_search(&mut self, _bytes: usize) {}
}

fn parse_inline_styled_with_metrics(
    text: &str,
    base_style: InlineStyle,
    metrics: &mut InlineSearchMetrics,
    emphasis_depth: usize,
) -> Vec<InlineSpan> {
    let mut spans = Vec::new();
    let mut backtick_search = None;
    let mut link_search = LinkSearch::default();
    let mut offset = 0;

    while offset < text.len() {
        metrics.record_inline_iteration();
        let remaining = &text[offset..];

        if let Some(escaped) = remaining.strip_prefix('\\')
            && let Some(ch) = escaped.chars().next()
        {
            let len = ch.len_utf8();
            push_span(&mut spans, &escaped[..len], base_style);
            offset += 1 + len;
            continue;
        }

        if remaining.starts_with('`') {
            let count = remaining.bytes().take_while(|&byte| byte == b'`').count();
            let delimiter = &remaining[..count];
            metrics.record_code_opening_run();

            if backtick_search
                .get_or_insert_with(|| BacktickSearch::new(text))
                .has_delimiter(offset + count, count)
            {
                let end = remaining[count..]
                    .find(delimiter)
                    .expect("backtick index must identify an existing delimiter");
                metrics.record_code_delimiter_search(end + count);
                let end = count + end;
                push_span(&mut spans, &remaining[count..end], base_style.with(InlineStyle::CODE));
                offset += end + count;
                continue;
            }

            push_span(&mut spans, delimiter, base_style);
            offset += count;
            continue;
        }

        if let Some((delimiter, style)) = [
            ("**", InlineStyle::BOLD),
            ("__", InlineStyle::BOLD),
            ("~~", InlineStyle::STRIKETHROUGH),
            ("*", InlineStyle::ITALIC),
            ("_", InlineStyle::ITALIC),
        ]
        .into_iter()
        .find(|(delimiter, _)| remaining.starts_with(delimiter))
        {
            if emphasis_depth >= MAX_EMPHASIS_NESTING_DEPTH {
                push_span(&mut spans, delimiter, base_style);
                offset += delimiter.len();
                continue;
            }

            let start = delimiter.len();
            if let Some(end) = remaining[start..].find(delimiter)
                && end != 0
            {
                let end = start + end;
                append_spans(
                    &mut spans,
                    parse_inline_styled_with_metrics(
                        &remaining[start..end],
                        base_style.with(style),
                        metrics,
                        emphasis_depth + 1,
                    ),
                );
                offset += end + start;
                continue;
            }
        }

        if remaining.starts_with('[')
            && let Some(link) = link_search.find(text, offset, metrics)
        {
            append_spans(
                &mut spans,
                parse_inline_styled_with_metrics(
                    &text[link.label_start..link.label_end],
                    base_style.with(InlineStyle::LINK),
                    metrics,
                    emphasis_depth,
                ),
            );
            push_span(&mut spans, " (", base_style.with(InlineStyle::LINK));
            push_span(
                &mut spans,
                &text[link.url_start..link.url_end],
                base_style.with(InlineStyle::LINK),
            );
            push_span(&mut spans, ")", base_style.with(InlineStyle::LINK));
            offset = link.url_end + 1;
            continue;
        }

        let ch = remaining.chars().next().unwrap();
        push_span(&mut spans, &remaining[..ch.len_utf8()], base_style);
        offset += ch.len_utf8();
    }

    spans
}

#[cfg(test)]
fn parse_inline_with_metrics(text: &str) -> (Vec<InlineSpan>, InlineSearchMetrics) {
    let mut metrics = InlineSearchMetrics::default();
    let spans = parse_inline_styled_with_metrics(text, InlineStyle::default(), &mut metrics, 0);
    (spans, metrics)
}

fn append_spans(destination: &mut Vec<InlineSpan>, source: Vec<InlineSpan>) {
    for span in source {
        push_span(destination, &span.text, span.style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_block_types() {
        let blocks = parse(
            "# Heading\n\nParagraph\n\n- bullet\n2. ordered\n> quote\n---\n```rust\nfn main() {}\n```\n",
        );

        assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(blocks[1], Block::Paragraph(_)));
        assert!(matches!(&blocks[2], Block::ListItem { marker, .. } if marker == "•"));
        assert!(matches!(&blocks[3], Block::ListItem { marker, .. } if marker == "2."));
        assert!(matches!(blocks[4], Block::Quote(_)));
        assert!(matches!(blocks[5], Block::Rule));
        assert!(matches!(&blocks[6], Block::Code(lines) if lines == &["fn main() {}"]));
    }

    fn spans_text(spans: &[InlineSpan]) -> String {
        spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[test]
    fn consecutive_blockquote_lines_flow_until_a_blank_line() {
        let blocks = parse("> first line\n> second line\n> third line\n\n> fourth\n> fifth\n");

        assert_eq!(blocks.len(), 2);
        let Block::Quote(first) = &blocks[0] else {
            panic!("expected first quote");
        };
        let Block::Quote(second) = &blocks[1] else {
            panic!("expected second quote");
        };
        assert_eq!(spans_text(first), "first line second line third line");
        assert_eq!(spans_text(second), "fourth fifth");
        assert!(first.iter().chain(second).all(|span| span.style.is_italic()));
    }

    #[test]
    fn list_items_include_indented_and_lazy_continuations() {
        let blocks = parse(
            "- unordered\n  indented continuation\nlazy continuation\n2. ordered\n    ordered indented\nordered lazy\n- next\n",
        );

        assert_eq!(blocks.len(), 3);
        assert!(matches!(
            &blocks[0],
            Block::ListItem { marker, spans }
                if marker == "•"
                    && spans_text(spans)
                        == "unordered indented continuation lazy continuation"
        ));
        assert!(matches!(
            &blocks[1],
            Block::ListItem { marker, spans }
                if marker == "2."
                    && spans_text(spans) == "ordered ordered indented ordered lazy"
        ));
        assert!(matches!(
            &blocks[2],
            Block::ListItem { marker, spans } if marker == "•" && spans_text(spans) == "next"
        ));
    }

    #[test]
    fn parses_tab_and_four_space_indented_code_blocks() {
        let blocks = parse(
            "\tfirst\n    second\n\n\tthird\n\nparagraph\n    fourth\n   only three spaces\n",
        );

        assert!(matches!(
            &blocks[0],
            Block::Code(lines) if lines == &["first", "second", "", "third"]
        ));
        assert!(matches!(&blocks[1], Block::Paragraph(spans) if spans_text(spans) == "paragraph"));
        assert!(matches!(&blocks[2], Block::Code(lines) if lines == &["fourth"]));
        assert!(
            matches!(&blocks[3], Block::Paragraph(spans) if spans_text(spans) == "only three spaces")
        );
    }

    #[test]
    fn parses_supported_inline_styles() {
        let spans =
            parse_inline("plain **bold** *italic* ~~strike~~ `code` [link](https://example.com)");

        assert!(spans.iter().any(|span| span.text == "bold" && span.style.is_bold()));
        assert!(spans.iter().any(|span| span.text == "italic" && span.style.is_italic()));
        assert!(spans.iter().any(|span| span.text == "strike" && span.style.is_strikethrough()));
        assert!(spans.iter().any(|span| span.text == "code" && span.style.is_code()));
        assert!(spans.iter().any(|span| span.text.contains("link") && span.style.is_link()));
        assert!(spans.iter().any(|span| span.text.contains("https://example.com")));
    }

    #[test]
    fn parses_normally_nested_emphasis() {
        let spans = parse_inline("**bold *italic ~~strike~~* end**");

        assert_eq!(spans_text(&spans), "bold italic strike end");
        assert!(spans.iter().any(|span| {
            span.text == "bold " && span.style.is_bold() && !span.style.is_italic()
        }));
        assert!(spans.iter().any(|span| {
            span.text == "italic "
                && span.style.is_bold()
                && span.style.is_italic()
                && !span.style.is_strikethrough()
        }));
        assert!(spans.iter().any(|span| {
            span.text == "strike"
                && span.style.is_bold()
                && span.style.is_italic()
                && span.style.is_strikethrough()
        }));
    }

    #[test]
    fn deeply_nested_emphasis_preserves_delimiters_at_the_depth_limit() {
        const TARGET_LEN: usize = 32 * 1024;
        const INNER_PATTERN: &str = "_nested_ ";
        const PREFIX: &str = "~~**__*";
        const SUFFIX: &str = "*__**~~";

        let inner =
            INNER_PATTERN.repeat((TARGET_LEN - PREFIX.len() - SUFFIX.len()) / INNER_PATTERN.len());
        let source = format!("{PREFIX}{inner}{SUFFIX}");
        assert!(source.len() <= TARGET_LEN);
        assert!(source.len() >= TARGET_LEN - INNER_PATTERN.len());

        let mut metrics = InlineSearchMetrics::default();
        let spans = parse_inline_styled_with_metrics(
            &source,
            InlineStyle::default(),
            &mut metrics,
            MAX_EMPHASIS_NESTING_DEPTH - 4,
        );

        assert_eq!(spans_text(&spans), inner);
        assert!(spans.iter().all(|span| {
            span.style.is_bold() && span.style.is_italic() && span.style.is_strikethrough()
        }));
    }

    #[test]
    fn malformed_and_incomplete_markup_is_preserved_safely() {
        let blocks = parse(
            "Text **without a close and [broken](url\n\n> *unterminated\n\n```\nunterminated",
        );

        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("expected paragraph");
        };
        assert_eq!(
            spans.iter().map(|span| span.text.as_str()).collect::<String>(),
            "Text **without a close and [broken](url"
        );
        assert!(matches!(blocks[1], Block::Quote(_)));
        assert!(matches!(&blocks[2], Block::Code(lines) if lines == &["unterminated"]));
    }

    #[test]
    fn bracket_heavy_links_have_bounded_searches_and_recover_after_malformed_input() {
        const BRACKETS: usize = 256 * 1024;

        let no_delimiter = "[".repeat(BRACKETS);
        let (spans, metrics) = parse_inline_with_metrics(&no_delimiter);
        assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>(), no_delimiter);
        assert_eq!(metrics.delimiter_searches, 1);
        assert_eq!(metrics.delimiter_bytes, BRACKETS - 1);
        assert_eq!(metrics.url_end_searches, 0);

        let missing_close = format!("{}](", "[".repeat(BRACKETS));
        let (spans, metrics) = parse_inline_with_metrics(&missing_close);
        assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>(), missing_close);
        assert_eq!(metrics.delimiter_searches, 1);
        assert_eq!(metrics.url_end_searches, 1);
        assert!(metrics.delimiter_bytes + metrics.url_end_bytes <= missing_close.len());

        let recovers = format!("{}](unterminated [valid](ok)", "[".repeat(BRACKETS));
        let (spans, metrics) = parse_inline_with_metrics(&recovers);
        assert!(spans.iter().any(|span| span.text == "valid (ok)" && span.style.is_link()));
        assert_eq!(metrics.delimiter_searches, 2);
        assert_eq!(metrics.url_end_searches, 2);
        assert!(metrics.delimiter_bytes <= recovers.len());
        assert!(metrics.url_end_bytes <= recovers.len());
    }

    #[test]
    fn unmatched_backtick_runs_have_bounded_work_and_recover_for_later_code() {
        const BACKTICKS: usize = 32 * 1024;

        let spans = parse_inline("before ``code ` inside`` after");
        assert!(spans.iter().any(|span| span.text == "code ` inside" && span.style.is_code()));

        let unmatched = "`".repeat(BACKTICKS);
        let (spans, metrics) = parse_inline_with_metrics(&unmatched);
        assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>(), unmatched);
        assert_eq!(metrics.inline_iterations, 1);
        assert_eq!(metrics.code_opening_runs, 1);
        assert_eq!(metrics.code_delimiter_searches, 0);
        assert_eq!(metrics.code_delimiter_bytes, 0);

        let recovers = "``malformed `valid` tail";
        let (spans, metrics) = parse_inline_with_metrics(recovers);
        assert_eq!(
            spans.iter().map(|span| span.text.as_str()).collect::<String>(),
            "``malformed valid tail"
        );
        assert!(spans.iter().any(|span| span.text == "valid" && span.style.is_code()));
        assert_eq!(metrics.code_opening_runs, 2);
        assert_eq!(metrics.code_delimiter_searches, 1);
        assert!(metrics.code_delimiter_bytes <= recovers.len());
    }

    #[test]
    fn highlighting_fixture_exercises_representative_blocks_and_styles() {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/highlighting-tests/markdown.md"
        ));
        let blocks = parse(source);

        for level in 1..=6 {
            assert!(
                blocks.iter().any(
                    |block| matches!(block, Block::Heading { level: actual, .. } if *actual == level)
                ),
                "missing heading level {level}"
            );
        }
        assert!(blocks.iter().filter(|block| matches!(block, Block::ListItem { .. })).count() >= 8);
        assert!(blocks.iter().any(|block| matches!(block, Block::Quote(_))));
        assert!(blocks.iter().filter(|block| matches!(block, Block::Code(_))).count() >= 5);
        assert!(blocks.iter().any(
            |block| matches!(block, Block::Code(lines) if lines.iter().any(|line| line.contains("Hello, world")))
        ));

        let spans = blocks.iter().filter_map(|block| match block {
            Block::Paragraph(spans)
            | Block::ListItem { spans, .. }
            | Block::Quote(spans)
            | Block::Heading { spans, .. } => Some(spans.as_slice()),
            Block::Rule | Block::Code(_) => None,
        });
        let styles: Vec<_> = spans.flatten().map(|span| span.style).collect();
        assert!(styles.iter().any(|style| style.is_bold()));
        assert!(styles.iter().any(|style| style.is_italic()));
        assert!(styles.iter().any(|style| style.is_strikethrough()));
        assert!(styles.iter().any(|style| style.is_code()));
        assert!(styles.iter().any(|style| style.is_link()));
    }
}

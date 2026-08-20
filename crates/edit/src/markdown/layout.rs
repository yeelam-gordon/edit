// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

use crate::helpers::{CoordType, Point};
use crate::unicode::MeasurementConfig;

use super::{Block, InlineSpan, InlineStyle, RenderedLine, RenderedLineKind, push_span};

pub fn render(blocks: &[Block], width: CoordType) -> Vec<RenderedLine> {
    let width = width.max(1);
    let mut lines = Vec::new();

    for (index, block) in blocks.iter().enumerate() {
        if index != 0 {
            lines.push(blank_line());
        }

        match block {
            Block::Heading { level, spans } => {
                wrap_spans(spans, RenderedLineKind::Heading(*level), width, &mut lines);
            }
            Block::Paragraph(spans) => {
                wrap_spans(spans, RenderedLineKind::Text, width, &mut lines);
            }
            Block::ListItem { marker, spans } => {
                let mut prefixed =
                    vec![InlineSpan { text: format!("{marker} "), style: InlineStyle::BOLD }];
                prefixed.extend_from_slice(spans);
                let hanging_indent = marker.chars().count() as CoordType + 1;
                wrap_spans_hanging(
                    &prefixed,
                    RenderedLineKind::Text,
                    width,
                    hanging_indent,
                    &" ".repeat(hanging_indent as usize),
                    &mut lines,
                );
            }
            Block::Quote(spans) => {
                let mut prefixed =
                    vec![InlineSpan { text: "│ ".to_string(), style: InlineStyle::BOLD }];
                prefixed.extend_from_slice(spans);
                wrap_spans_hanging(&prefixed, RenderedLineKind::Quote, width, 2, "│ ", &mut lines);
            }
            Block::Rule => {
                lines.push(RenderedLine {
                    kind: RenderedLineKind::Rule,
                    spans: vec![InlineSpan {
                        text: "─".repeat(width as usize),
                        style: InlineStyle::BOLD,
                    }],
                });
            }
            Block::Code(code) => {
                if code.is_empty() {
                    lines.push(RenderedLine {
                        kind: RenderedLineKind::Code,
                        spans: vec![InlineSpan {
                            text: "  ".to_string(),
                            style: InlineStyle::CODE,
                        }],
                    });
                } else {
                    for code_line in code {
                        let spans = [InlineSpan {
                            text: format!("  {code_line}"),
                            style: InlineStyle::CODE,
                        }];
                        wrap_spans(&spans, RenderedLineKind::Code, width, &mut lines);
                    }
                }
            }
        }
    }

    if lines.is_empty() {
        lines.push(blank_line());
    }
    lines
}

pub fn render_message(message: &str, width: CoordType) -> Vec<RenderedLine> {
    let mut lines = Vec::new();
    let spans = [InlineSpan { text: message.to_string(), style: InlineStyle::BOLD }];
    wrap_spans(&spans, RenderedLineKind::Unavailable, width.max(1), &mut lines);
    lines
}

fn blank_line() -> RenderedLine {
    RenderedLine {
        kind: RenderedLineKind::Text,
        spans: vec![InlineSpan { text: " ".to_string(), style: InlineStyle::default() }],
    }
}

fn wrap_spans(
    spans: &[InlineSpan],
    kind: RenderedLineKind,
    width: CoordType,
    output: &mut Vec<RenderedLine>,
) {
    wrap_spans_hanging(spans, kind, width, 0, "", output);
}

fn wrap_spans_hanging(
    spans: &[InlineSpan],
    kind: RenderedLineKind,
    width: CoordType,
    hanging_indent: CoordType,
    continuation_prefix: &str,
    output: &mut Vec<RenderedLine>,
) {
    let text: String = spans.iter().map(|span| span.text.as_str()).collect();
    if text.is_empty() {
        output.push(RenderedLine {
            kind,
            spans: vec![InlineSpan { text: " ".to_string(), style: InlineStyle::default() }],
        });
        return;
    }

    let mut start = 0;
    let hanging_indent = hanging_indent.min((width - 1).max(0));
    if hanging_indent == 0 {
        let bytes = text.as_bytes();
        let mut measurement = MeasurementConfig::new(&bytes).with_word_wrap_column(width);
        let mut row = 0;

        while start < text.len() {
            let mut end = measurement.goto_visual(Point { x: CoordType::MAX, y: row }).offset;
            if end <= start {
                end = text[start..]
                    .char_indices()
                    .nth(1)
                    .map_or(text.len(), |(advance, _)| start + advance);
            }

            output.push(RenderedLine { kind, spans: slice_spans(spans, start, end) });
            start = end;
            row += 1;
        }
        return;
    }

    let mut first_line = true;
    while start < text.len() {
        let line_width = if first_line { width } else { width - hanging_indent };
        let bytes = &text.as_bytes()[start..];
        let mut measurement = MeasurementConfig::new(&bytes).with_word_wrap_column(line_width);
        let mut end = start + measurement.goto_visual(Point { x: CoordType::MAX, y: 0 }).offset;
        if end <= start {
            end = text[start..]
                .char_indices()
                .nth(1)
                .map_or(text.len(), |(advance, _)| start + advance);
        }

        let mut line_spans = Vec::new();
        if !first_line && hanging_indent > 0 {
            line_spans.push(InlineSpan {
                text: continuation_prefix.to_string(),
                style: if continuation_prefix.trim().is_empty() {
                    InlineStyle::default()
                } else {
                    InlineStyle::BOLD
                },
            });
        }
        line_spans.extend(slice_spans(spans, start, end));
        output.push(RenderedLine { kind, spans: line_spans });
        start = end;
        first_line = false;
    }
}

fn slice_spans(spans: &[InlineSpan], start: usize, end: usize) -> Vec<InlineSpan> {
    let mut result = Vec::new();
    let mut span_start = 0;

    for span in spans {
        let span_end = span_start + span.text.len();
        let overlap_start = start.max(span_start);
        let overlap_end = end.min(span_end);

        if overlap_start < overlap_end {
            push_span(
                &mut result,
                &span.text[overlap_start - span_start..overlap_end - span_start],
                span.style,
            );
        }

        span_start = span_end;
        if span_start >= end {
            break;
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::super::parser::parse_inline;
    use super::*;

    fn line_text(line: &RenderedLine) -> String {
        line.spans.iter().map(|span| span.text.as_str()).collect()
    }

    #[test]
    fn unicode_wrapping_preserves_text_and_style_boundaries() {
        let spans = parse_inline("你好 **世界🙂 café** τέλος");
        let mut lines = Vec::new();
        wrap_spans(&spans, RenderedLineKind::Text, 7, &mut lines);

        let rendered: String = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .map(|span| span.text.as_str())
            .collect();
        assert_eq!(rendered, "你好 世界🙂 café τέλος");

        let bold: String = lines
            .iter()
            .flat_map(|line| line.spans.iter())
            .filter(|span| span.style.is_bold())
            .map(|span| span.text.as_str())
            .collect();
        assert_eq!(bold, "世界🙂 café");
        assert!(lines.iter().flat_map(|line| &line.spans).all(|span| !span.text.is_empty()));
    }

    #[test]
    fn quote_source_lines_flow_without_rendered_blank_lines() {
        let lines = render(&super::super::parse("> first\n> second\n> third\n"), 80);
        assert_eq!(lines.len(), 1);
        assert_eq!(line_text(&lines[0]), "│ first second third");

        let lines = render(&super::super::parse("> first\n\n> second\n"), 80);
        assert_eq!(lines.len(), 3);
        assert_eq!(line_text(&lines[0]), "│ first");
        assert_eq!(line_text(&lines[1]), " ");
        assert_eq!(line_text(&lines[2]), "│ second");
    }

    #[test]
    fn wrapped_quote_lines_keep_the_quote_marker() {
        let lines = render(
            &super::super::parse(
                "> this is a long quote that wraps across several visual lines in a narrow pane",
            ),
            20,
        );

        assert!(lines.len() >= 2);
        assert!(lines.iter().all(|line| line_text(line).starts_with("│ ")));

        let rendered = lines
            .iter()
            .map(|line| line_text(line).strip_prefix("│ ").unwrap().to_string())
            .collect::<String>();
        assert_eq!(
            rendered,
            "this is a long quote that wraps across several visual lines in a narrow pane"
        );
    }

    #[test]
    fn list_wrapping_uses_marker_width_as_hanging_indent() {
        for (source, prefix) in [
            ("- alpha beta gamma delta epsilon", "  "),
            ("12. alpha beta gamma delta epsilon", "    "),
        ] {
            let lines = render(&super::super::parse(source), 12);
            assert!(lines.len() >= 2);
            assert!(lines.iter().skip(1).all(|line| line_text(line).starts_with(prefix)));

            let rendered = lines
                .iter()
                .enumerate()
                .map(|(index, line)| {
                    let text = line_text(line);
                    if index == 0 {
                        text.split_once(' ').unwrap().1.to_string()
                    } else {
                        text[prefix.len()..].to_string()
                    }
                })
                .collect::<String>();
            assert_eq!(rendered, "alpha beta gamma delta epsilon");
        }
    }
}

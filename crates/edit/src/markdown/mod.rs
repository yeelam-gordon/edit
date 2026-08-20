// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

mod layout;
mod parser;

pub use layout::{render, render_message};
pub use parser::parse;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineStyle(u8);

impl InlineStyle {
    const BOLD: Self = Self(1);
    const ITALIC: Self = Self(2);
    const STRIKETHROUGH: Self = Self(4);
    const CODE: Self = Self(8);
    const LINK: Self = Self(16);

    const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn is_bold(self) -> bool {
        self.0 & Self::BOLD.0 != 0
    }

    pub const fn is_italic(self) -> bool {
        self.0 & Self::ITALIC.0 != 0
    }

    pub const fn is_strikethrough(self) -> bool {
        self.0 & Self::STRIKETHROUGH.0 != 0
    }

    pub const fn is_code(self) -> bool {
        self.0 & Self::CODE.0 != 0
    }

    pub const fn is_link(self) -> bool {
        self.0 & Self::LINK.0 != 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineSpan {
    pub text: String,
    pub style: InlineStyle,
}

fn push_span(spans: &mut Vec<InlineSpan>, text: &str, style: InlineStyle) {
    if text.is_empty() {
        return;
    }

    if let Some(last) = spans.last_mut()
        && last.style == style
    {
        last.text.push_str(text);
    } else {
        spans.push(InlineSpan { text: text.to_string(), style });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderedLineKind {
    Text,
    Heading(u8),
    Quote,
    Rule,
    Code,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedLine {
    pub kind: RenderedLineKind,
    pub spans: Vec<InlineSpan>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading { level: u8, spans: Vec<InlineSpan> },
    Paragraph(Vec<InlineSpan>),
    ListItem { marker: String, spans: Vec<InlineSpan> },
    Quote(Vec<InlineSpan>),
    Rule,
    Code(Vec<String>),
}

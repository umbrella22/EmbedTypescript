//! Reject suppressions while preserving comment-like text inside literals.
use tsrs_ast::{Kind, Node, SourceFile};
use tsrs_core::P;

fn literal_spans(node: P<Node>, file: P<SourceFile>, spans: &mut Vec<(usize, usize)>) {
    if matches!(
        node.kind(),
        Kind::StringLiteral
            | Kind::NoSubstitutionTemplateLiteral
            | Kind::RegularExpressionLiteral
            | Kind::TemplateHead
            | Kind::TemplateMiddle
            | Kind::TemplateTail
    ) {
        spans.push((
            tsrs_scanner::get_token_pos_of_node(node, file, false) as usize,
            node.end().expect_source("parsed literal") as usize,
        ));
    }
    node.for_each_child(&mut |child| {
        literal_spans(child, file, spans);
        false
    });
}

pub(crate) fn check_directives(file: P<SourceFile>, violations: &mut Vec<String>) {
    let mut spans = Vec::new();
    literal_spans(file.as_node(), file, &mut spans);
    spans.sort_unstable();
    let mut masked = file.text().as_bytes().to_vec();
    for (start, end) in spans {
        for byte in &mut masked[start..end] {
            if !matches!(*byte, b'\r' | b'\n') {
                *byte = b' ';
            }
        }
    }
    let text = String::from_utf8(masked).expect("only complete literal spans masked");
    let mut scanner = tsrs_scanner::Scanner::new();
    scanner.set_text(tsrs_core::alloc_str(&text));
    scanner.set_skip_trivia(false);
    let directive = regex::Regex::new(r"@ts-(?:ignore|expect-error|nocheck)\b").unwrap();
    loop {
        let token = scanner.scan();
        if token == Kind::EndOfFile {
            break;
        }
        if matches!(
            token,
            Kind::SingleLineCommentTrivia | Kind::MultiLineCommentTrivia
        ) && directive.is_match(scanner.token_text())
        {
            violations.push(format!(
                "{}: type-check suppression comments are forbidden",
                file.file_name()
            ));
        }
    }
}

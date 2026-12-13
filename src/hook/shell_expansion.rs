//! The shell's expansions, bounded and judged: the collectors that read a `${…}` body, a
//! backtick substitution and a `$(…)` substitution, the token rules bash reads every word by,
//! and the predicates a literal expression, subscript or name passes. The module reads the walk
//! for one reason: a body the parenthesis collector could not close is named by the walk.

use std::{iter::Peekable, str::Chars};

use super::shell_substitution::unclosed;

/// A brace bash does not count decides where an expansion ends, and the collector cannot follow.
pub(super) const BRACE: &str = "brace in parameter expansion is not statically inspectable";

/// The quoting a collector or a walk is inside.
#[derive(Debug, Clone, Copy)]
pub(super) enum Quote {
    None,
    Single,
    Double,
}

/// What a `$(`…`)` holds.
pub(super) enum Collected {
    Arithmetic(String),
    Command(String),
}

/// Reads a `${…}` body to the brace that balances the one consumed. Braces are counted and
/// nothing else: bash ends an expansion at the first unescaped `}` and counts no `{` but the
/// one that opens a nested expansion. A body that does not close is refused on the brace bash
/// would not have counted, when the text holds one, and as unterminated otherwise.
pub(super) fn collect_braced(chars: &mut Peekable<Chars<'_>>) -> Result<String, &'static str> {
    let mut body = String::new();
    let mut depth = 1_u32;
    let mut uncounted = false;
    let mut before = '\0';
    let mut before_before = '\0';
    for ch in chars.by_ref() {
        match ch {
            '{' => {
                depth += 1;
                uncounted |= !opens_expansion(before, before_before);
            }
            '}' => depth -= 1,
            _ => {}
        }
        before_before = before;
        before = ch;
        if depth == 0 {
            return Ok(body);
        }
        if depth > 32 {
            return Err("parameter nesting limit exceeded");
        }
        body.push(ch);
    }
    if uncounted {
        return Err(BRACE);
    }
    Err("unterminated parameter expansion")
}

/// Whether the `{` just read opens a nested expansion: a `$` stands before it, and that `$` is
/// not escaped.
fn opens_expansion(before: char, before_before: char) -> bool {
    before == '$' && before_before != '\\'
}

/// Reads a backtick body to the closing backtick, by bash's rule: the first backtick not
/// preceded by a backslash ends the substitution, and one that a backslash precedes is a
/// literal backtick inside it. Such a body is refused: the collector would end it where bash
/// reads on.
pub(super) fn collect_backticked(chars: &mut Peekable<Chars<'_>>) -> Result<String, &'static str> {
    let mut body = String::new();
    let mut backslashes = 0_u32;
    for ch in chars.by_ref() {
        if ch == '\\' {
            backslashes += 1;
        } else {
            if ch == '`' {
                if backslashes % 2 == 1 {
                    return Err("backtick substitution body is not statically inspectable");
                }
                return Ok(body);
            }
            backslashes = 0;
        }
        body.push(ch);
    }
    Err("unterminated command substitution")
}

/// Reads a `$(…)` body to the parenthesis that balances the one consumed, keeping depth,
/// quotes and escapes. A body that does not close is named by the walk when the walk refuses
/// the text read — a here-document, a comment or a bare `case` in it makes bash count the
/// parentheses differently — and is unterminated otherwise.
pub(super) fn collect_parenthesized(
    chars: &mut Peekable<Chars<'_>>,
) -> Result<String, &'static str> {
    let mut body = String::new();
    let mut depth = 1_u32;
    let mut quote = Quote::None;
    let mut escaped = false;
    for ch in chars.by_ref() {
        if escaped {
            body.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            body.push(ch);
            continue;
        }
        update_nested(ch, &mut quote, &mut depth);
        if depth == 0 {
            return Ok(body);
        }
        if depth > 32 {
            return Err("command nesting limit exceeded");
        }
        body.push(ch);
    }
    Err(unclosed(&body, "unterminated command substitution"))
}

fn update_nested(ch: char, quote: &mut Quote, depth: &mut u32) {
    match (*quote, ch) {
        (Quote::Single, '\'') | (Quote::Double, '"') => *quote = Quote::None,
        (Quote::None, '\'') => *quote = Quote::Single,
        (Quote::None, '"') => *quote = Quote::Double,
        (Quote::None, '(') => *depth += 1,
        (Quote::None, ')') => *depth -= 1,
        _ => {}
    }
}

/// `$(` already consumed: `$((` opens an arithmetic expansion only when the parenthesis that
/// closes the expression is followed by another; otherwise it is a command substitution
/// whose body begins with `(`. A backslash-newline before either parenthesis is removed,
/// as bash removes it before it reads the next character.
pub(super) fn command_substitution(
    chars: &mut Peekable<Chars<'_>>,
) -> Result<Collected, &'static str> {
    skip_continuations(chars);
    if chars.peek() != Some(&'(') {
        return collect_parenthesized(chars).map(Collected::Command);
    }
    chars.next();
    let expression = collect_parenthesized(chars)?;
    skip_continuations(chars);
    if chars.peek() == Some(&')') {
        chars.next();
        return Ok(Collected::Arithmetic(expression));
    }
    let rest = collect_parenthesized(chars)?;
    Ok(Collected::Command(format!("({expression}){rest}")))
}

/// bash removes a backslash-newline pair before it reads the next character. Every
/// look-ahead that names an operator calls this first.
pub(super) fn skip_continuations(chars: &mut Peekable<Chars<'_>>) {
    while chars.peek() == Some(&'\\') {
        let mut look = chars.clone();
        look.next();
        if look.peek() != Some(&'\n') {
            return;
        }
        chars.next();
        chars.next();
    }
}

/// The next character bash reads, a backslash-newline pair being removed first: the one
/// look-ahead of the lexer and of the walk.
pub(super) fn next_significant(chars: &mut Peekable<Chars<'_>>) -> Option<char> {
    skip_continuations(chars);
    chars.peek().copied()
}

/// bash's blanks: space and tab, and a carriage return that ends a line. Every other
/// whitespace is word text for bash.
pub(super) fn is_blank(chars: &mut Peekable<Chars<'_>>, ch: char) -> bool {
    matches!(ch, ' ' | '\t') || (ch == '\r' && chars.peek() == Some(&'\n'))
}

/// Reads to the first `]`: the old arithmetic form `$[…]`, which nests nothing.
pub(super) fn bracketed(chars: &mut Peekable<Chars<'_>>) -> Result<String, &'static str> {
    let mut expression = String::new();
    for ch in chars.by_ref() {
        if ch == ']' {
            return Ok(expression);
        }
        expression.push(ch);
    }
    Err("unterminated arithmetic expansion")
}

/// An expression passes only when every character is a decimal digit, an arithmetic
/// operator, a parenthesis or ASCII whitespace: nothing in it can name a value or a command.
pub(super) fn arithmetic_expression(expression: &str) -> Result<(), &'static str> {
    let literal = expression.chars().all(|ch| {
        ch.is_ascii_digit() || ch.is_ascii_whitespace() || "+-*/%<>=!&^|~?:,()".contains(ch)
    });
    if literal {
        return Ok(());
    }
    Err("arithmetic expression is not statically inspectable")
}

/// A subscript passes only as a run of decimal digits, or exactly `@` or `*`.
pub(super) fn literal_subscript(subscript: &str) -> Result<(), &'static str> {
    let literal = matches!(subscript, "@" | "*")
        || (!subscript.is_empty() && subscript.chars().all(|ch| ch.is_ascii_digit()));
    if literal {
        return Ok(());
    }
    Err("array subscript is not statically inspectable")
}

/// The length of the name at the start of the text; zero when there is none.
pub(super) fn name_length(text: &str) -> usize {
    let mut chars = text.chars();
    if !chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
    {
        return 0;
    }
    chars
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .count()
        + 1
}

/// A name and nothing else.
pub(super) fn whole_name(text: &str) -> bool {
    !text.is_empty() && name_length(text) == text.len()
}

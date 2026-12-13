//! The body of a `${…}` expansion: the structures it nests, its plain data under an
//! admitted set of characters, and the leading shape bash evaluates.

use std::{iter::Peekable, str::Chars};

use super::shell_expansion::{
    BRACE, Collected, arithmetic_expression, bracketed, collect_backticked, collect_braced,
    command_substitution, literal_subscript, name_length, whole_name,
};
use super::shell_substitution::inspectable_substitution;

/// Reads a body at any depth: its structures are collected and checked, its plain data is
/// held to the admitted set, and its leading shape is read last.
pub(super) fn parameter_body(
    body: &str,
    depth: u32,
    output: &mut Vec<String>,
) -> Result<(), &'static str> {
    if depth > 32 {
        return Err("parameter nesting limit exceeded");
    }
    let mut chars = body.chars().peekable();
    let mut before: Option<char> = None;
    let mut index = 0_usize;
    while let Some(ch) = chars.next() {
        if matches!(ch, '$' | '`') {
            structure(&mut chars, ch, depth, output)?;
            before = None;
        } else {
            plain_character(ch, before, chars.peek().copied(), index)?;
            before = Some(ch);
        }
        index += 1;
    }
    parameter_shape(body)
}

/// What a `$` or a backtick starts inside a body; a `$` that starts nothing is plain data.
fn structure(
    chars: &mut Peekable<Chars<'_>>,
    start: char,
    depth: u32,
    output: &mut Vec<String>,
) -> Result<(), &'static str> {
    if start == '`' {
        return push_collected(collect_backticked(chars)?, output);
    }
    match chars.peek() {
        Some('(') => {
            chars.next();
            collected_substitution(chars, output)
        }
        Some('{') => {
            chars.next();
            let nested = collect_braced(chars)?;
            parameter_body(&nested, depth + 1, output)
        }
        Some('[') => {
            chars.next();
            arithmetic_expression(&bracketed(chars)?)
        }
        _ => Ok(()),
    }
}

/// A collected `$(`…`)`: an arithmetic expression is checked, a command body is pushed.
fn collected_substitution(
    chars: &mut Peekable<Chars<'_>>,
    output: &mut Vec<String>,
) -> Result<(), &'static str> {
    match command_substitution(chars)? {
        Collected::Arithmetic(expression) => arithmetic_expression(&expression),
        Collected::Command(collected) => push_collected(collected, output),
    }
}

/// A command body nested in an expansion: no brace may hide in it; then it is pushed.
fn push_collected(collected: String, output: &mut Vec<String>) -> Result<(), &'static str> {
    braces_anywhere(&collected)?;
    inspectable_substitution(&collected)?;
    output.push(collected);
    Ok(())
}

fn braces_anywhere(body: &str) -> Result<(), &'static str> {
    if body.contains(['{', '}']) {
        return Err(BRACE);
    }
    Ok(())
}

/// One character of plain data: the brace rule, the two positions of `@`, the admitted set.
fn plain_character(
    ch: char,
    before: Option<char>,
    after: Option<char>,
    index: usize,
) -> Result<(), &'static str> {
    if ch == '{' {
        return Err(BRACE);
    }
    let admitted = if ch == '@' {
        index == 0
            || (index == 1 && before == Some('#'))
            || (before == Some('[') && after == Some(']'))
    } else {
        admitted(ch)
    };
    if admitted {
        return Ok(());
    }
    Err("character in parameter expansion is not admitted")
}

/// The set: the ASCII letters, the digits, `_`, the space, the operator characters, and
/// every character from U+00A0 up. Every control character is refused first.
fn admitted(ch: char) -> bool {
    if ch.is_control() {
        return false;
    }
    ch.is_ascii_alphanumeric() || ch >= '\u{00A0}' || "_ :-+=?#%/^,.[]@*!$;|&<>~".contains(ch)
}

/// Reads the leading shape of a body and nothing else: the positions bash evaluates.
fn parameter_shape(body: &str) -> Result<(), &'static str> {
    match body.strip_prefix('!') {
        Some(_) => listing(skip_prefix(body)),
        None => shape_after_prefix(skip_prefix(body)),
    }
}

/// Skips a leading `!` first, then at most one leading `#`, and only when a length form
/// follows it — a name character, `[`, `@` or `*`. The other order, a `#` before the `!`, is
/// no valid bash and is not read.
fn skip_prefix(body: &str) -> &str {
    let inner = body.strip_prefix('!').unwrap_or(body);
    inner
        .strip_prefix('#')
        .filter(|after| length_form(after))
        .unwrap_or(inner)
}

/// A name character, `[`, `@` or `*`: what follows the length operator.
fn length_form(rest: &str) -> bool {
    rest.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || "_[*@".contains(ch))
}

/// After a leading `!`: only the listings `${!name[@]}`, `${!name[*]}` and `${!name*}` pass;
/// anything else is an indirect expansion.
fn listing(rest: &str) -> Result<(), &'static str> {
    let name = name_length(rest);
    let listed = rest
        .get(name..)
        .is_some_and(|tail| matches!(tail, "[@]" | "[*]" | "*"));
    if name > 0 && listed {
        return Ok(());
    }
    Err("indirect parameter expansion is unsupported")
}

/// The parameter a body starts with, then its subscript or its substring offset.
fn shape_after_prefix(rest: &str) -> Result<(), &'static str> {
    let Some(length) = parameter_length(rest) else {
        return Ok(());
    };
    let (parameter, after) = rest.split_at(length);
    match after.strip_prefix('[') {
        Some(after_bracket) if whole_name(parameter) => subscript_and_offset(after_bracket),
        _ => offset(after),
    }
}

/// A name, one special parameter or a run of digits: how many characters the parameter takes.
fn parameter_length(rest: &str) -> Option<usize> {
    let mut chars = rest.chars();
    let first = chars.next()?;
    if first.is_ascii_alphabetic() || first == '_' {
        return Some(name_length(rest));
    }
    if first.is_ascii_digit() {
        return Some(rest.chars().take_while(char::is_ascii_digit).count());
    }
    "@*#?-$!".contains(first).then_some(1)
}

/// The subscript up to `]` is checked as a literal; what follows is read as an offset.
fn subscript_and_offset(rest: &str) -> Result<(), &'static str> {
    let Some((subscript, after)) = rest.split_once(']') else {
        return Err("unterminated parameter expansion");
    };
    literal_subscript(subscript)?;
    offset(after)
}

/// A `:` that starts a substring expansion: the offset and the length, each an expression.
fn offset(rest: &str) -> Result<(), &'static str> {
    let Some(after_colon) = rest.strip_prefix(':') else {
        return Ok(());
    };
    if after_colon
        .chars()
        .next()
        .is_some_and(|ch| "-=+?".contains(ch))
    {
        return Ok(());
    }
    let (offset, length) = after_colon.split_once(':').unwrap_or((after_colon, ""));
    arithmetic_expression(offset)?;
    arithmetic_expression(length)
}

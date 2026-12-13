//! The builtins bash evaluates an argument of: `let`, the declaration family, `printf -v`,
//! `read`, `test -v` and `unset`.

use super::{
    shell_expansion::{arithmetic_expression, literal_subscript, name_length, whole_name},
    shell_lexer::Word,
};

/// The check of the words of one builtin.
type Check = fn(&[Word]) -> Result<(), &'static str>;

/// Every builtin that evaluates an argument, with the check of its words: the one list the
/// analyzer consults (`check`) and this module reads, so that the two cannot drift.
const CHECKS: &[(&str, Check)] = &[
    ("let", literal_let),
    ("declare", declarations),
    ("typeset", declarations),
    ("local", declarations),
    ("readonly", compound_assignments),
    ("export", compound_assignments),
    ("printf", printf_variable),
    ("test", test_variable),
    ("read", read_variable),
    ("unset", unset_variable),
];

/// The reason of a word that is no statically readable variable name.
const NAME: &str = "variable name is not statically inspectable";

/// The check of a builtin that evaluates an argument; `None` for any other command.
pub(super) fn check(command: &str) -> Option<Check> {
    CHECKS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, check)| *check)
}

/// `let`: every word is an assignment to plain names of expressions written with literals
/// alone. A dynamic word cannot be read.
fn literal_let(words: &[Word]) -> Result<(), &'static str> {
    for word in words {
        if word.dynamic {
            return Err("arithmetic expression is not statically inspectable");
        }
        arithmetic_expression(&without_assignments(&word.text))?;
    }
    Ok(())
}

/// The word without the assignments it makes — a plain name that begins a token, followed by
/// one `=`. What is left is what bash evaluates; a comparison keeps its name.
fn without_assignments(text: &str) -> String {
    let mut rest = String::new();
    let mut tail = text;
    let mut in_name = false;
    while !tail.is_empty() {
        let name = if in_name { 0 } else { name_length(tail) };
        let assigned = name > 0
            && tail
                .get(name..)
                .is_some_and(|after| after.starts_with('=') && !after.starts_with("=="));
        if assigned {
            tail = tail.get(name + 1..).unwrap_or_default();
            in_name = false;
        } else {
            let ch = tail.chars().next().unwrap_or_default();
            rest.push(ch);
            in_name = ch.is_ascii_alphanumeric() || ch == '_';
            tail = tail.get(ch.len_utf8()..).unwrap_or_default();
        }
    }
    rest
}

/// A word written as an option — its text begins with `-` — whose value is dynamic: bash may
/// read any option in it, `declare -i` or `printf -v` among them, and the check of its text
/// sees none of that.
fn dynamic_options(words: &[Word]) -> Result<(), &'static str> {
    let written = words
        .iter()
        .any(|word| word.dynamic && word.text.starts_with('-'));
    if written {
        return Err("dynamic builtin option");
    }
    Ok(())
}

/// `declare`, `typeset` and `local`: an option word sets no attribute that evaluates — a word
/// that begins with `+` removes an attribute and sets none — a value is no compound
/// assignment, a name is literal, and no option word is dynamic.
fn declarations(words: &[Word]) -> Result<(), &'static str> {
    for word in words {
        match word.text.chars().next() {
            Some('-') => attribute(&word.text)?,
            Some('+') => {}
            _ => {
                compound_assignment(word)?;
                variable_name(&word.text, word.dynamic)?;
            }
        }
    }
    dynamic_options(words)
}

/// An option word with `i` sets the integer attribute, with `n` a nameref.
fn attribute(option: &str) -> Result<(), &'static str> {
    if option.contains('i') {
        return Err("arithmetic expression is not statically inspectable");
    }
    if option.contains('n') {
        return Err("indirect parameter expansion is unsupported");
    }
    Ok(())
}

/// A value that begins with `(`: a compound array assignment, whose subscripts bash
/// evaluates when the command runs.
fn compound_assignment(word: &Word) -> Result<(), &'static str> {
    let compound = word
        .text
        .split_once('=')
        .is_some_and(|(_, value)| value.starts_with('('));
    if compound {
        return Err("compound array assignment is not statically inspectable");
    }
    Ok(())
}

fn compound_assignments(words: &[Word]) -> Result<(), &'static str> {
    for word in words {
        compound_assignment(word)?;
    }
    dynamic_options(words)
}

/// A word given where a builtin expects a variable name: a plain name, or a name with a
/// literal subscript — and never dynamic.
fn variable_name(text: &str, dynamic: bool) -> Result<(), &'static str> {
    let name = text.split('=').next().unwrap_or_default();
    let literal = match name.split_once('[') {
        Some((head, subscript)) => subscripted(head, subscript)?,
        None => whole_name(name),
    };
    if literal && !dynamic {
        return Ok(());
    }
    Err(NAME)
}

/// A name, a subscript in brackets and nothing after it. A subscript that is not literal is
/// refused with its own reason.
fn subscripted(head: &str, subscript: &str) -> Result<bool, &'static str> {
    if let Some(inner) = subscript.strip_suffix(']') {
        literal_subscript(inner)?;
        return Ok(whole_name(head));
    }
    Ok(false)
}

/// `printf`: bash reads options until the first operand — a `-v` word takes the word after
/// it as the name, attached or separate, and `--` ends the options. In this order: a dynamic
/// word written as an option is refused, a `-v` name is checked as one, and a dynamic word
/// standing among the options, which may be any option, is refused.
fn printf_variable(words: &[Word]) -> Result<(), &'static str> {
    dynamic_options(words)?;
    let operands = first_operand(words);
    for (index, word) in words.iter().enumerate() {
        if index >= operands {
            return Ok(());
        }
        if word.text == "-v" {
            let name = words.get(index + 1).cloned().unwrap_or_default();
            variable_name(&name.text, name.dynamic)?;
        }
        if let Some(name) = word.text.strip_prefix("-v").filter(|name| !name.is_empty()) {
            variable_name(name, word.dynamic)?;
        }
        if word.dynamic {
            return Err("dynamic word where printf may read an option");
        }
    }
    Ok(())
}

/// Where the operands of `printf` begin: after `--`, or at the first literal word that is
/// neither an option nor the name a `-v` word takes.
fn first_operand(words: &[Word]) -> usize {
    let mut index = 0;
    while let Some(word) = words.get(index) {
        if word.text == "--" {
            return index + 1;
        }
        if word.text == "-v" {
            index += 2;
        } else if !word.dynamic && !word.text.starts_with('-') {
            return index;
        } else {
            index += 1;
        }
    }
    index
}

/// `test`: the word after a `-v` word is a name, and is checked as one. A dynamic word that
/// is not the last argument stands where bash may read an operator, `-v` among them: it is
/// refused. The last argument is never an operator.
fn test_variable(words: &[Word]) -> Result<(), &'static str> {
    for pair in words.windows(2) {
        let (word, next) = (pair.first(), pair.get(1).cloned().unwrap_or_default());
        if word.is_some_and(|word| word.text == "-v") {
            variable_name(&next.text, next.dynamic)?;
        }
        if word.is_some_and(|word| word.dynamic) {
            return Err("dynamic word where test may read an operator");
        }
    }
    Ok(())
}

/// `read`: option words are skipped, and the one word after a run of `<` or `>` words. Every
/// other word is checked as a name. The rule pairs no option with its value, so a word that
/// follows an option word may be that value: its reason says so.
fn read_variable(words: &[Word]) -> Result<(), &'static str> {
    let mut redirection = false;
    let mut option = false;
    for word in words {
        let operator = matches!(word.text.as_str(), "<" | ">");
        if operator {
            redirection = true;
        } else if redirection {
            redirection = false;
        } else if !word.text.starts_with('-') {
            variable_name(&word.text, word.dynamic)
                .map_err(|reason| value_or_name(reason, option))?;
        }
        option = !operator && word.text.starts_with('-');
    }
    dynamic_options(words)
}

/// The reason of a word refused right after an option word of `read`: it may be the value of
/// that option, which the gate cannot tell from a name.
fn value_or_name(reason: &'static str, after_option: bool) -> &'static str {
    const VALUE_OR_NAME: &str = "read option value or variable name is not statically inspectable";
    match (after_option, reason) {
        (true, NAME) => VALUE_OR_NAME,
        _ => reason,
    }
}

/// `unset`: option words are skipped.
fn unset_variable(words: &[Word]) -> Result<(), &'static str> {
    for word in words {
        if !word.text.starts_with('-') {
            variable_name(&word.text, word.dynamic)?;
        }
    }
    dynamic_options(words)
}

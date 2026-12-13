//! The walk over a collected substitution body, a `$(…)` one or a `<(`…`)` one. bash does not
//! end a substitution at a `)` inside a `case` or `select` pattern, a here-document or a
//! comment, and the collector does: such text inside a body is refused rather than trusted.

use std::{iter::Peekable, str::Chars};

use super::shell_expansion::{
    Quote, bracketed, collect_backticked, collect_braced, collect_parenthesized,
    command_substitution, is_blank, next_significant, skip_continuations,
};

const NOT_INSPECTABLE: &str = "command substitution body is not statically inspectable";
const BARE_KEYWORD: &str =
    "command substitution body is not statically inspectable; quote the words case and select";

/// bash's own word delimiters, outside quotes.
const DELIMITERS: &str = "|&;()<>";

/// Walks the body with quote and escape state and refuses what the collector may end early.
pub(super) fn inspectable_substitution(body: &str) -> Result<(), &'static str> {
    let mut walk = Walk {
        chars: body.chars().peekable(),
        quote: Quote::None,
        boundary: true,
    };
    while let Some(ch) = walk.chars.next() {
        match walk.quote {
            Quote::None => walk.unquoted(ch)?,
            Quote::Single => walk.single(ch),
            Quote::Double => walk.double(ch)?,
        }
    }
    Ok(())
}

/// The reason of a body a collector could not close: what the walk refuses in the text it
/// read, when it refuses; else the collector's own reason.
pub(super) fn unclosed(body: &str, own: &'static str) -> &'static str {
    inspectable_substitution(body).err().unwrap_or(own)
}

struct Walk<'a> {
    chars: Peekable<Chars<'a>>,
    quote: Quote,
    /// Whether the next character begins a word.
    boundary: bool,
}

impl Walk<'_> {
    /// Inside apostrophes only the apostrophe counts.
    fn single(&mut self, ch: char) {
        if ch == '\'' {
            self.quote = Quote::None;
        }
    }

    /// Inside double quotes.
    fn double(&mut self, ch: char) -> Result<(), &'static str> {
        match ch {
            '"' => self.quote = Quote::None,
            '\\' => self.escape(),
            '$' | '`' => self.nested(ch)?,
            _ => {}
        }
        Ok(())
    }

    /// Outside quotes: the quote marks and the escape.
    fn unquoted(&mut self, ch: char) -> Result<(), &'static str> {
        match ch {
            '\'' => {
                self.quote = Quote::Single;
                self.boundary = false;
            }
            '"' => {
                self.quote = Quote::Double;
                self.boundary = false;
            }
            '\\' => self.escape(),
            _ => return self.unquoted_text(ch),
        }
        Ok(())
    }

    /// Outside quotes, past the quote marks and the escape.
    fn unquoted_text(&mut self, ch: char) -> Result<(), &'static str> {
        if ch == '$' || ch == '`' {
            return self.nested(ch);
        }
        if ch == '(' && next_significant(&mut self.chars) == Some('(') {
            return self.arithmetic_command();
        }
        if ch == '<' || ch == '>' {
            return self.redirect(ch);
        }
        if self.ends_word(ch) {
            self.boundary = true;
            return Ok(());
        }
        self.text(ch)
    }

    /// `((`…`))`: an arithmetic command, read by its own rule when the body is lexed. The `)`
    /// that closes it is still to come and ends the word.
    fn arithmetic_command(&mut self) -> Result<(), &'static str> {
        self.chars.next();
        collect_parenthesized(&mut self.chars)?;
        Ok(())
    }

    /// `<` or `>`: `<<` is a here-document operator or a here-string, a parenthesis right
    /// after the character a process substitution stepped over like a nested expansion, and
    /// anything else a redirection, which ends the word.
    fn redirect(&mut self, ch: char) -> Result<(), &'static str> {
        match next_significant(&mut self.chars) {
            Some('<') if ch == '<' => {
                self.chars.next();
                self.redirection()
            }
            Some('(') => {
                self.chars.next();
                collect_parenthesized(&mut self.chars)?;
                self.boundary = false;
                Ok(())
            }
            _ => {
                self.boundary = true;
                Ok(())
            }
        }
    }

    /// The character after `<<`: a here-string `<<<` passes whole, `<<` and `<<-` open a
    /// here-document.
    fn redirection(&mut self) -> Result<(), &'static str> {
        if next_significant(&mut self.chars) == Some('<') {
            self.chars.next();
            self.boundary = true;
            return Ok(());
        }
        Err(NOT_INSPECTABLE)
    }

    /// An escape keeps the next character in the word; a line continuation is removed and
    /// leaves the word as it was.
    fn escape(&mut self) {
        match self.chars.next() {
            Some('\n') | None => {}
            Some(_) => self.boundary = false,
        }
    }

    /// `$(`…`)`, `${…}`, `$[…]`, `<(`…`)` or a backtick body: stepped over, each read by its
    /// own rule when the body is lexed. The word goes on after it, as it does for bash.
    fn nested(&mut self, start: char) -> Result<(), &'static str> {
        if start == '`' {
            collect_backticked(&mut self.chars)?;
        } else {
            self.expansion()?;
        }
        self.boundary = false;
        Ok(())
    }

    /// `$(`…`)`, `${…}` or `$[…]` after the dollar; a `$` before anything else is word text.
    fn expansion(&mut self) -> Result<(), &'static str> {
        match next_significant(&mut self.chars) {
            Some('(') => {
                self.chars.next();
                command_substitution(&mut self.chars)?;
            }
            Some('{') => {
                self.chars.next();
                collect_braced(&mut self.chars)?;
            }
            Some('[') => {
                self.chars.next();
                bracketed(&mut self.chars)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether the character ends a word for bash: a newline, a blank or a delimiter.
    fn ends_word(&mut self, ch: char) -> bool {
        ch == '\n' || DELIMITERS.contains(ch) || is_blank(&mut self.chars, ch)
    }

    /// A character inside a word: a comment at a word begin, and the bare words `case` and
    /// `select`, which the walk cannot place in or out of command position.
    fn text(&mut self, ch: char) -> Result<(), &'static str> {
        if self.boundary {
            if ch == '#' {
                return Err(NOT_INSPECTABLE);
            }
            if (ch == 'c' && self.spells("ase")) || (ch == 's' && self.spells("elect")) {
                return Err(BARE_KEYWORD);
            }
        }
        self.boundary = false;
        Ok(())
    }

    /// Whether the characters to come spell the rest of a word that ends there. bash removes
    /// a backslash-newline pair between two letters, and so does this reading.
    fn spells(&self, rest: &str) -> bool {
        let mut look = self.chars.clone();
        for expected in rest.chars() {
            skip_continuations(&mut look);
            if look.next() != Some(expected) {
                return false;
            }
        }
        skip_continuations(&mut look);
        let Some(next) = look.next() else {
            return true;
        };
        DELIMITERS.contains(next) || next == '\n' || is_blank(&mut look, next)
    }
}

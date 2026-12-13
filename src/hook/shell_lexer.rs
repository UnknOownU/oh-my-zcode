use std::{iter::Peekable, str::Chars};

use super::shell_expansion::{
    Collected, Quote, arithmetic_expression, bracketed, collect_backticked, collect_braced,
    collect_parenthesized, command_substitution, is_blank, next_significant,
};
use super::shell_parameter::parameter_body;
use super::shell_substitution::inspectable_substitution;

#[derive(Debug, Default, Clone)]
pub(super) struct Word {
    pub text: String,
    pub dynamic: bool,
}

#[derive(Debug, Default)]
pub(super) struct Lexed {
    pub segments: Vec<Vec<Word>>,
    pub substitutions: Vec<String>,
}

struct Lexer<'a> {
    chars: Peekable<Chars<'a>>,
    word: Word,
    words: Vec<Word>,
    output: Lexed,
    quote: Quote,
    /// Whether a quote opened the current word, an empty pair included: then a `#` is word text.
    opened: bool,
    /// Whether the current word holds a backslash kept as one: then the next escape keeps its
    /// backslash too, as in a Windows path, without reading the word again.
    backslash: bool,
}

pub(super) fn lex(command: &str) -> Result<Lexed, &'static str> {
    if command.len() > 1_048_576 {
        return Err("command size limit exceeded");
    }
    let mut lexer = Lexer {
        chars: command.chars().peekable(),
        word: Word::default(),
        words: Vec::new(),
        output: Lexed::default(),
        quote: Quote::None,
        opened: false,
        backslash: false,
    };
    while let Some(ch) = lexer.chars.next() {
        lexer.consume(ch)?;
    }
    if !matches!(lexer.quote, Quote::None) {
        return Err("unterminated quote");
    }
    lexer.segment();
    Ok(lexer.output)
}

impl Lexer<'_> {
    fn word(&mut self) {
        self.opened = false;
        self.backslash = false;
        if !self.word.text.is_empty() || self.word.dynamic {
            self.words.push(std::mem::take(&mut self.word));
        }
    }

    fn segment(&mut self) {
        self.word();
        if !self.words.is_empty() {
            self.output.segments.push(std::mem::take(&mut self.words));
        }
    }

    /// A character of the current word. A backslash is remembered, so that an escape is not
    /// read against the whole word again.
    fn push(&mut self, ch: char) {
        self.backslash |= ch == '\\';
        self.word.text.push(ch);
    }

    fn consume(&mut self, ch: char) -> Result<(), &'static str> {
        match self.quote {
            Quote::Single => {
                if ch == '\'' {
                    self.quote = Quote::None;
                } else {
                    self.push(ch);
                }
            }
            Quote::Double => self.double(ch)?,
            Quote::None => self.unquoted(ch)?,
        }
        Ok(())
    }

    fn double(&mut self, ch: char) -> Result<(), &'static str> {
        match ch {
            '"' => self.quote = Quote::None,
            '\\' => self.escape()?,
            '$' => self.dollar()?,
            '`' => self.backtick()?,
            _ => self.push(ch),
        }
        Ok(())
    }

    /// Outside quotes. A backslash-newline pair is removed before anything reads the word:
    /// it is a line continuation for bash, never an escape and never a path's backslash.
    fn unquoted(&mut self, ch: char) -> Result<(), &'static str> {
        if ch == '\\' && self.chars.peek() == Some(&'\n') {
            self.chars.next();
            return Ok(());
        }
        match ch {
            '\'' | '"' => {
                self.open_quote(ch);
                Ok(())
            }
            '\\' => self.escape(),
            '$' => self.dollar(),
            '`' => self.backtick(),
            _ => self.separator_or_text(ch),
        }
    }

    /// An apostrophe or a double quote opens the current word, which may stay empty.
    fn open_quote(&mut self, ch: char) {
        self.quote = if ch == '\'' {
            Quote::Single
        } else {
            Quote::Double
        };
        self.opened = true;
    }

    fn separator_or_text(&mut self, ch: char) -> Result<(), &'static str> {
        if self.command_structure(ch)? {
            return Ok(());
        }
        match ch {
            '#' if self.begins_word() => self.comment(),
            '\0' => return Err("NUL in shell input"),
            _ if is_blank(&mut self.chars, ch) => self.word(),
            _ => self.push(ch),
        }
        Ok(())
    }

    /// Whether a word begins here: at a line start and after a blank or an operator. Nothing
    /// was read into it, no expansion stands in it, and no quote opened it.
    fn begins_word(&self) -> bool {
        self.word.text.is_empty() && !self.word.dynamic && !self.opened
    }

    /// A `#` at the begin of a word: a comment to the end of the line.
    fn comment(&mut self) {
        let _ = self.chars.by_ref().find(|next| *next == '\n');
        self.segment();
    }

    /// An operator character: `<` and `>` are redirections, `((` opens an arithmetic
    /// command, and every character of `"\n;|&()"` ends the segment.
    fn command_structure(&mut self, ch: char) -> Result<bool, &'static str> {
        if ch == '<' || ch == '>' {
            return self.redirection(ch).map(|()| true);
        }
        if ch == '(' && next_significant(&mut self.chars) == Some('(') {
            self.chars.next();
            let expression = collect_parenthesized(&mut self.chars)?;
            return arithmetic_expression(&expression).map(|()| true);
        }
        if !"\n;|&()".contains(ch) {
            return Ok(false);
        }
        self.segment();
        Ok(true)
    }

    /// `<` or `>`: a word of its own, so that `head()` sees the redirection. A parenthesis
    /// that follows it directly opens a process substitution, read like a command
    /// substitution; the word goes on after it, as it does for bash. After `<<<` bash answers
    /// a syntax error on that parenthesis, not a here-string: nothing runs either way.
    fn redirection(&mut self, ch: char) -> Result<(), &'static str> {
        self.word();
        self.words.push(Word {
            text: ch.to_string(),
            dynamic: false,
        });
        if next_significant(&mut self.chars) != Some('(') {
            return Ok(());
        }
        self.chars.next();
        let body = collect_parenthesized(&mut self.chars)?;
        self.inspect_and_push(body)?;
        self.word.dynamic = true;
        Ok(())
    }

    /// A collected command-substitution body: refused when its end is in doubt, then pushed
    /// to be inspected like any other command text.
    fn inspect_and_push(&mut self, body: String) -> Result<(), &'static str> {
        inspectable_substitution(&body)?;
        self.output.substitutions.push(body);
        Ok(())
    }

    fn escape(&mut self) -> Result<(), &'static str> {
        if self.literal_backslash() {
            self.push('\\');
            return Ok(());
        }
        let Some(ch) = self.chars.next() else {
            return Err("trailing escape");
        };
        if ch != '\n' {
            self.push(ch);
        }
        Ok(())
    }

    fn literal_backslash(&mut self) -> bool {
        if matches!(self.quote, Quote::Double) {
            return self
                .chars
                .peek()
                .is_some_and(|ch| !"$`\"\\\n".contains(*ch));
        }
        self.backslash
            || self.word.text.ends_with(':')
            || matches!(self.word.text.as_str(), "." | "..")
    }

    fn dollar(&mut self) -> Result<(), &'static str> {
        self.word.dynamic = true;
        match next_significant(&mut self.chars) {
            Some('(') => self.substitution(),
            Some('[') => {
                self.chars.next();
                let expression = bracketed(&mut self.chars)?;
                arithmetic_expression(&expression)
            }
            Some('{') => {
                self.chars.next();
                let body = collect_braced(&mut self.chars)?;
                parameter_body(&body, 1, &mut self.output.substitutions)
            }
            _ => {
                while self
                    .chars
                    .peek()
                    .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                {
                    self.chars.next();
                }
                Ok(())
            }
        }
    }

    /// `$(` outside a body: an arithmetic expression is checked, a command body is
    /// inspected and pushed.
    fn substitution(&mut self) -> Result<(), &'static str> {
        self.chars.next();
        match command_substitution(&mut self.chars)? {
            Collected::Arithmetic(expression) => arithmetic_expression(&expression),
            Collected::Command(body) => self.inspect_and_push(body),
        }
    }

    fn backtick(&mut self) -> Result<(), &'static str> {
        let body = collect_backticked(&mut self.chars)?;
        self.output.substitutions.push(body);
        self.word.dynamic = true;
        Ok(())
    }
}

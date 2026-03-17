#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub program: String,
    pub args: Vec<String>,
}

pub fn parse_line(input: &str) -> Result<Option<ParsedCommand>, String> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return Ok(None);
    }

    let mut tokens = tokens.into_iter();
    let program = tokens.next().expect("token list is not empty");

    Ok(Some(ParsedCommand {
        program,
        args: tokens.collect(),
    }))
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    #[derive(Copy, Clone)]
    enum State {
        Normal,
        SingleQuoted,
        DoubleQuoted,
    }

    let mut state = State::Normal;
    let mut chars = input.chars();
    let mut token = String::new();
    let mut token_open = false;
    let mut tokens = Vec::new();

    while let Some(ch) = chars.next() {
        match state {
            State::Normal => match ch {
                ' ' | '\t' => {
                    if token_open {
                        tokens.push(std::mem::take(&mut token));
                        token_open = false;
                    }
                }
                '\'' => {
                    state = State::SingleQuoted;
                    token_open = true;
                }
                '"' => {
                    state = State::DoubleQuoted;
                    token_open = true;
                }
                '\\' => {
                    let escaped = chars
                        .next()
                        .ok_or_else(|| "trailing escape sequence".to_string())?;
                    token.push(escaped);
                    token_open = true;
                }
                _ => {
                    token.push(ch);
                    token_open = true;
                }
            },
            State::SingleQuoted => {
                if ch == '\'' {
                    state = State::Normal;
                } else {
                    token.push(ch);
                }
            }
            State::DoubleQuoted => match ch {
                '"' => state = State::Normal,
                '\\' => {
                    let escaped = chars
                        .next()
                        .ok_or_else(|| "trailing escape sequence".to_string())?;
                    token.push(escaped);
                }
                _ => token.push(ch),
            },
        }
    }

    match state {
        State::Normal => {
            if token_open {
                tokens.push(token);
            }
            Ok(tokens)
        }
        State::SingleQuoted => Err("unterminated single-quoted string".to_string()),
        State::DoubleQuoted => Err("unterminated double-quoted string".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_line, ParsedCommand};

    #[test]
    fn parses_simple_commands() {
        let parsed = parse_line("ls src").expect("parse should succeed");
        assert_eq!(
            parsed,
            Some(ParsedCommand {
                program: "ls".to_string(),
                args: vec!["src".to_string()],
            })
        );
    }

    #[test]
    fn preserves_quoted_arguments() {
        let parsed = parse_line("echo \"hello world\" ''").expect("parse should succeed");
        assert_eq!(
            parsed,
            Some(ParsedCommand {
                program: "echo".to_string(),
                args: vec!["hello world".to_string(), "".to_string()],
            })
        );
    }

    #[test]
    fn rejects_unterminated_strings() {
        let error = parse_line("echo \"unterminated")
            .expect_err("unterminated strings should be rejected");
        assert!(error.contains("unterminated"));
    }
}
use crate::output::OutputMode;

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

pub fn extract_output_mode(args: &[String]) -> Result<(Vec<String>, Option<OutputMode>), String> {
    let mut output_mode = None;
    let mut filtered = Vec::with_capacity(args.len());

    for arg in args {
        let next_mode = match arg.as_str() {
            "--json" => Some(OutputMode::Json),
            "--xml" => Some(OutputMode::Xml),
            _ => None,
        };

        if let Some(next_mode) = next_mode {
            match output_mode {
                Some(existing_mode) if existing_mode != next_mode => {
                    return Err(
                        "global output flags '--json' and '--xml' are mutually exclusive"
                            .to_string(),
                    );
                }
                _ => output_mode = Some(next_mode),
            }
            continue;
        }

        filtered.push(arg.clone());
    }

    Ok((filtered, output_mode))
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
                    match escaped {
                        'n' => token.push('\n'),
                        't' => token.push('\t'),
                        'r' => token.push('\r'),
                        '\\' => token.push('\\'),
                        '"' => token.push('"'),
                        _ => token.push(escaped),
                    }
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
    use super::{ParsedCommand, extract_output_mode, parse_line};
    use crate::output::OutputMode;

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
    fn parses_supported_double_quoted_escape_sequences() {
        let parsed = parse_line("echo \"line\\nnext\\tindent\\\\slash\\\"quote\"")
            .expect("parse should succeed");

        assert_eq!(
            parsed,
            Some(ParsedCommand {
                program: "echo".to_string(),
                args: vec!["line\nnext\tindent\\slash\"quote".to_string()],
            })
        );
    }

    #[test]
    fn rejects_unterminated_strings() {
        let error =
            parse_line("echo \"unterminated").expect_err("unterminated strings should be rejected");
        assert!(error.contains("unterminated"));
    }

    #[test]
    fn extracts_global_output_mode_flags() {
        let (args, output_mode) = extract_output_mode(&[
            "--json".to_string(),
            "src".to_string(),
            "--json".to_string(),
        ])
        .expect("duplicate output mode flags should be accepted");

        assert_eq!(args, vec!["src".to_string()]);
        assert_eq!(output_mode, Some(OutputMode::Json));
    }

    #[test]
    fn rejects_conflicting_global_output_mode_flags() {
        let error = extract_output_mode(&["--json".to_string(), "--xml".to_string()])
            .expect_err("conflicting output mode flags should fail");
        assert!(error.contains("mutually exclusive"));
    }
}

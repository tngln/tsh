use crate::output::OutputMode;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedCommand {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedirectMode {
    Write,
    Append,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedRedirect {
    pub mode: RedirectMode,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedPipeline {
    pub commands: Vec<ParsedCommand>,
    pub redirect: Option<ParsedRedirect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlOperator {
    Always,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSegment {
    pub operator: Option<ControlOperator>,
    pub pipeline: ParsedPipeline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLine {
    pub segments: Vec<ParsedSegment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Pipe,
    AndAnd,
    OrOr,
    Semicolon,
    RedirectWrite,
    RedirectAppend,
}

pub fn parse_line(input: &str) -> Result<Option<ParsedCommand>, String> {
    parse_line_with_env(input, &HashMap::new(), 0)
}

pub fn parse_line_with_env(
    input: &str,
    env_vars: &HashMap<String, String>,
    last_exit_status: i32,
) -> Result<Option<ParsedCommand>, String> {
    let parsed = parse_compound_line_with_env(input, env_vars, last_exit_status)?;
    let Some(parsed) = parsed else {
        return Ok(None);
    };

    if parsed.segments.len() != 1 {
        return Err("expected a single command".to_string());
    }

    let segment = parsed
        .segments
        .into_iter()
        .next()
        .expect("segment should exist");
    if segment.pipeline.commands.len() != 1 || segment.pipeline.redirect.is_some() {
        return Err("expected a single command".to_string());
    }

    Ok(segment.pipeline.commands.into_iter().next())
}

pub fn parse_compound_line(input: &str) -> Result<Option<ParsedLine>, String> {
    parse_compound_line_with_env(input, &HashMap::new(), 0)
}

pub fn parse_compound_line_with_env(
    input: &str,
    env_vars: &HashMap<String, String>,
    last_exit_status: i32,
) -> Result<Option<ParsedLine>, String> {
    let tokens = tokenize(input, env_vars, last_exit_status)?;
    if tokens.is_empty() {
        return Ok(None);
    }

    let mut index = 0;
    let mut segments = Vec::new();
    let mut next_operator = None;

    while index < tokens.len() {
        let (pipeline, next_index) = parse_pipeline(&tokens, index)?;
        segments.push(ParsedSegment {
            operator: next_operator,
            pipeline,
        });
        index = next_index;

        if index >= tokens.len() {
            break;
        }

        next_operator = Some(match tokens.get(index) {
            Some(Token::AndAnd) => ControlOperator::And,
            Some(Token::OrOr) => ControlOperator::Or,
            Some(Token::Semicolon) => ControlOperator::Always,
            Some(other) => {
                return Err(format!(
                    "expected command separator, found {}",
                    token_label(other)
                ));
            }
            None => break,
        });
        index += 1;

        if index >= tokens.len() {
            return Err("line cannot end with a control operator".to_string());
        }
    }

    Ok(Some(ParsedLine { segments }))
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

fn parse_pipeline(tokens: &[Token], start: usize) -> Result<(ParsedPipeline, usize), String> {
    let mut commands = Vec::new();
    let mut index = start;

    loop {
        let (command, next_index) = parse_command(tokens, index)?;
        commands.push(command);
        index = next_index;

        match tokens.get(index) {
            Some(Token::Pipe) => {
                index += 1;
                if matches!(
                    tokens.get(index),
                    None | Some(Token::Pipe)
                        | Some(Token::AndAnd)
                        | Some(Token::OrOr)
                        | Some(Token::Semicolon)
                        | Some(Token::RedirectWrite)
                        | Some(Token::RedirectAppend)
                ) {
                    return Err("pipe operator must be followed by a command".to_string());
                }
            }
            _ => break,
        }
    }

    let redirect = match tokens.get(index) {
        Some(Token::RedirectWrite) | Some(Token::RedirectAppend) => {
            let mode = match tokens.get(index) {
                Some(Token::RedirectWrite) => RedirectMode::Write,
                Some(Token::RedirectAppend) => RedirectMode::Append,
                _ => unreachable!(),
            };
            let path = match tokens.get(index + 1) {
                Some(Token::Word(value)) => value.clone(),
                Some(other) => {
                    return Err(format!(
                        "redirection requires a path, found {}",
                        token_label(other)
                    ));
                }
                None => return Err("redirection requires a path".to_string()),
            };
            index += 2;
            Some(ParsedRedirect { mode, path })
        }
        _ => None,
    };

    Ok((ParsedPipeline { commands, redirect }, index))
}

fn parse_command(tokens: &[Token], start: usize) -> Result<(ParsedCommand, usize), String> {
    let mut parts = Vec::new();
    let mut index = start;

    while let Some(token) = tokens.get(index) {
        match token {
            Token::Word(value) => {
                parts.push(value.clone());
                index += 1;
            }
            Token::Pipe
            | Token::AndAnd
            | Token::OrOr
            | Token::Semicolon
            | Token::RedirectWrite
            | Token::RedirectAppend => break,
        }
    }

    if parts.is_empty() {
        return Err("expected a command".to_string());
    }

    let mut parts = parts.into_iter();
    let program = parts.next().expect("command must include a program");
    Ok((
        ParsedCommand {
            program,
            args: parts.collect(),
        },
        index,
    ))
}

fn token_label(token: &Token) -> String {
    match token {
        Token::Word(value) => format!("argument '{value}'"),
        Token::Pipe => "`|`".to_string(),
        Token::AndAnd => "`&&`".to_string(),
        Token::OrOr => "`||`".to_string(),
        Token::Semicolon => "`;`".to_string(),
        Token::RedirectWrite => "`>`".to_string(),
        Token::RedirectAppend => "`>>`".to_string(),
    }
}

fn tokenize(
    input: &str,
    env_vars: &HashMap<String, String>,
    last_exit_status: i32,
) -> Result<Vec<Token>, String> {
    #[derive(Copy, Clone)]
    enum State {
        Normal,
        SingleQuoted,
        DoubleQuoted,
    }

    let mut state = State::Normal;
    let mut chars = input.chars().peekable();
    let mut token = String::new();
    let mut token_open = false;
    let mut tokens = Vec::new();

    while let Some(ch) = chars.next() {
        match state {
            State::Normal => match ch {
                ' ' | '\t' => {
                    if token_open {
                        tokens.push(Token::Word(std::mem::take(&mut token)));
                        token_open = false;
                    }
                }
                '#' if !token_open => break,
                '\'' => {
                    state = State::SingleQuoted;
                    token_open = true;
                }
                '"' => {
                    state = State::DoubleQuoted;
                    token_open = true;
                }
                '$' => {
                    token.push_str(&expand_variable(&mut chars, env_vars, last_exit_status)?);
                    token_open = true;
                }
                '\\' => {
                    let escaped = chars
                        .next()
                        .ok_or_else(|| "trailing escape sequence".to_string())?;
                    token.push(escaped);
                    token_open = true;
                }
                '|' => {
                    if token_open {
                        tokens.push(Token::Word(std::mem::take(&mut token)));
                        token_open = false;
                    }
                    if chars.next_if_eq(&'|').is_some() {
                        tokens.push(Token::OrOr);
                    } else {
                        tokens.push(Token::Pipe);
                    }
                }
                '&' => {
                    if token_open {
                        tokens.push(Token::Word(std::mem::take(&mut token)));
                        token_open = false;
                    }
                    if chars.next_if_eq(&'&').is_some() {
                        tokens.push(Token::AndAnd);
                    } else {
                        return Err("unsupported operator '&'; use '&&'".to_string());
                    }
                }
                ';' => {
                    if token_open {
                        tokens.push(Token::Word(std::mem::take(&mut token)));
                        token_open = false;
                    }
                    tokens.push(Token::Semicolon);
                }
                '>' => {
                    if token_open {
                        tokens.push(Token::Word(std::mem::take(&mut token)));
                        token_open = false;
                    }
                    if chars.next_if_eq(&'>').is_some() {
                        tokens.push(Token::RedirectAppend);
                    } else {
                        tokens.push(Token::RedirectWrite);
                    }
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
                '$' => {
                    token.push_str(&expand_variable(&mut chars, env_vars, last_exit_status)?);
                }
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
                tokens.push(Token::Word(token));
            }
            Ok(tokens)
        }
        State::SingleQuoted => Err("unterminated single-quoted string".to_string()),
        State::DoubleQuoted => Err("unterminated double-quoted string".to_string()),
    }
}

fn expand_variable(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    env_vars: &HashMap<String, String>,
    last_exit_status: i32,
) -> Result<String, String> {
    match chars.peek().copied() {
        Some('?') => {
            chars.next();
            Ok(last_exit_status.to_string())
        }
        Some('{') => {
            chars.next();
            let mut name = String::new();
            while let Some(ch) = chars.next() {
                if ch == '}' {
                    return Ok(env_vars.get(&name).cloned().unwrap_or_default());
                }
                name.push(ch);
            }
            Err("unterminated variable expansion".to_string())
        }
        Some(ch) if is_variable_start(ch) => {
            let mut name = String::new();
            while let Some(ch) = chars.peek().copied() {
                if is_variable_continue(ch) {
                    name.push(ch);
                    chars.next();
                } else {
                    break;
                }
            }
            Ok(env_vars.get(&name).cloned().unwrap_or_default())
        }
        _ => Ok("$".to_string()),
    }
}

fn is_variable_start(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphabetic()
}

fn is_variable_continue(ch: char) -> bool {
    ch == '_' || ch.is_ascii_alphanumeric()
}

#[cfg(test)]
mod tests {
    use super::{
        ControlOperator, ParsedCommand, ParsedRedirect, ParsedSegment, RedirectMode,
        extract_output_mode, parse_compound_line, parse_compound_line_with_env, parse_line,
        parse_line_with_env,
    };
    use crate::output::OutputMode;
    use std::collections::HashMap;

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
    fn expands_variables_and_comments() {
        let mut env = HashMap::new();
        env.insert("FOO".to_string(), "bar".to_string());
        let parsed = parse_compound_line_with_env("echo $FOO ${FOO} $? # comment", &env, 17)
            .expect("parse should succeed")
            .expect("line should exist");
        assert_eq!(
            parsed.segments[0].pipeline.commands[0],
            ParsedCommand {
                program: "echo".to_string(),
                args: vec!["bar".to_string(), "bar".to_string(), "17".to_string()],
            }
        );
    }

    #[test]
    fn does_not_expand_single_quoted_variables() {
        let mut env = HashMap::new();
        env.insert("FOO".to_string(), "bar".to_string());
        let parsed = parse_line_with_env("echo '$FOO'", &env, 0).expect("parse should succeed");
        assert_eq!(
            parsed,
            Some(ParsedCommand {
                program: "echo".to_string(),
                args: vec!["$FOO".to_string()],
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
    fn parses_pipelines_links_and_redirections() {
        let parsed = parse_compound_line("echo a | wc -l > out.txt && pwd; echo done")
            .expect("compound parse should succeed")
            .expect("compound parse should produce a line");

        assert_eq!(parsed.segments.len(), 3);
        assert_eq!(
            parsed.segments[0],
            ParsedSegment {
                operator: None,
                pipeline: super::ParsedPipeline {
                    commands: vec![
                        ParsedCommand {
                            program: "echo".to_string(),
                            args: vec!["a".to_string()],
                        },
                        ParsedCommand {
                            program: "wc".to_string(),
                            args: vec!["-l".to_string()],
                        },
                    ],
                    redirect: Some(ParsedRedirect {
                        mode: RedirectMode::Write,
                        path: "out.txt".to_string(),
                    }),
                },
            }
        );
        assert_eq!(parsed.segments[1].operator, Some(ControlOperator::And));
        assert_eq!(parsed.segments[2].operator, Some(ControlOperator::Always));
    }

    #[test]
    fn rejects_unterminated_strings() {
        let error =
            parse_line("echo \"unterminated").expect_err("unterminated strings should be rejected");
        assert!(error.contains("unterminated"));
    }

    #[test]
    fn rejects_invalid_operator_sequences() {
        let error =
            parse_compound_line("echo hi | | wc").expect_err("invalid pipe sequences should fail");
        assert!(error.contains("pipe operator"));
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

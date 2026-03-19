use crate::command::{CommandSignature, FlagKind};
use std::collections::BTreeMap;

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgType {
    String,
    Int,
    Bool,
    Path,
    Enum(&'static [&'static str]),
}

impl ArgType {
    pub fn label(&self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Int => "Int",
            Self::Bool => "Bool",
            Self::Path => "Path",
            Self::Enum(_) => "Enum",
        }
    }

    fn hint(&self) -> &'static str {
        match self {
            Self::String => "provide a text value",
            Self::Int => "use a whole number such as 1 or 42",
            Self::Bool => "use true or false",
            Self::Path => "provide a workspace-relative or absolute path",
            Self::Enum(_) => "choose one of the documented values",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedValue {
    String(String),
    Int(i64),
    Bool(bool),
    Path(String),
    Enum(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedValue {
    One(TypedValue),
    Many(Vec<TypedValue>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedArgs {
    positionals: BTreeMap<String, ParsedValue>,
    flags: BTreeMap<String, TypedValue>,
}

impl ParsedArgs {
    pub fn string(&self, name: &str) -> Option<&str> {
        if let Some(value) = self.positionals.get(name) {
            return string_from_parsed(value);
        }

        self.flags.get(name).and_then(string_from_typed)
    }

    pub fn int(&self, name: &str) -> Option<i64> {
        if let Some(value) = self.positionals.get(name) {
            return int_from_parsed(value);
        }

        self.flags.get(name).and_then(int_from_typed)
    }

    #[allow(dead_code)]
    pub fn bool(&self, name: &str) -> Option<bool> {
        if let Some(value) = self.positionals.get(name) {
            return bool_from_parsed(value);
        }

        self.flags.get(name).and_then(bool_from_typed)
    }

    pub fn flag_enabled(&self, name: &str) -> bool {
        matches!(self.flags.get(name), Some(TypedValue::Bool(true)))
    }

    pub fn strings(&self, name: &str) -> Option<Vec<&str>> {
        match self.positionals.get(name) {
            Some(ParsedValue::Many(values)) => {
                Some(values.iter().filter_map(string_from_typed).collect())
            }
            _ => None,
        }
    }
}

pub fn parse(signature: &CommandSignature, raw_args: &[String]) -> Result<ParsedArgs, String> {
    let mut flags = BTreeMap::new();
    let mut positionals = Vec::new();
    let mut index = 0;

    while index < raw_args.len() {
        let token = &raw_args[index];

        if token == "--" {
            if signature
                .positionals
                .iter()
                .any(|positional| positional.variadic)
            {
                positionals.push(token.clone());
                index += 1;
                continue;
            }
            positionals.extend_from_slice(&raw_args[(index + 1)..]);
            break;
        }

        if let Some(flag) = token.strip_prefix("--") {
            let (name, inline_value) = match flag.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (flag, None),
            };

            let signature_flag = signature
                .flags
                .iter()
                .find(|candidate| candidate.long == name)
                .ok_or_else(|| format!("unknown flag '--{name}'"))?;

            match &signature_flag.kind {
                FlagKind::Switch => {
                    if inline_value.is_some() {
                        return Err(format!("flag '--{name}' does not take a value"));
                    }
                    flags.insert(signature_flag.long.to_string(), TypedValue::Bool(true));
                }
                FlagKind::Value(kind) => {
                    let value = match inline_value {
                        Some(value) => value.to_string(),
                        None => {
                            index += 1;
                            raw_args
                                .get(index)
                                .cloned()
                                .ok_or_else(|| format!("flag '--{name}' requires a value"))?
                        }
                    };

                    flags.insert(
                        signature_flag.long.to_string(),
                        convert_value(&value, kind, signature_flag.long)?,
                    );
                }
            }

            index += 1;
            continue;
        }

        if let Some(short_flag) = token.strip_prefix('-') {
            if short_flag.is_empty() || short_flag.len() != 1 {
                positionals.push(token.clone());
                index += 1;
                continue;
            }

            let short_name = short_flag
                .chars()
                .next()
                .expect("single-character short flag is present");

            let signature_flag = signature
                .flags
                .iter()
                .find(|candidate| candidate.short == Some(short_name))
                .ok_or_else(|| format!("unknown flag '-{short_name}'"))?;

            match &signature_flag.kind {
                FlagKind::Switch => {
                    flags.insert(signature_flag.long.to_string(), TypedValue::Bool(true));
                }
                FlagKind::Value(kind) => {
                    index += 1;
                    let value = raw_args
                        .get(index)
                        .ok_or_else(|| format!("flag '-{short_name}' requires a value"))?;

                    flags.insert(
                        signature_flag.long.to_string(),
                        convert_value(value, kind, signature_flag.long)?,
                    );
                }
            }

            index += 1;
            continue;
        }

        positionals.push(token.clone());
        index += 1;
    }

    let mut parsed_positionals = BTreeMap::new();
    let mut remaining = positionals.as_slice();

    for positional in &signature.positionals {
        if positional.variadic {
            if remaining.is_empty() {
                if positional.required {
                    return Err(format!("missing required argument '{}'", positional.name));
                }
                break;
            }

            let values = remaining
                .iter()
                .map(|value| convert_value(value, &positional.kind, positional.name))
                .collect::<Result<Vec<_>, _>>()?;

            parsed_positionals.insert(positional.name.to_string(), ParsedValue::Many(values));
            remaining = &[];
            continue;
        }

        let Some(raw_value) = remaining.first() else {
            if positional.required {
                return Err(format!("missing required argument '{}'", positional.name));
            }
            continue;
        };

        parsed_positionals.insert(
            positional.name.to_string(),
            ParsedValue::One(convert_value(raw_value, &positional.kind, positional.name)?),
        );
        remaining = &remaining[1..];
    }

    if let Some(unexpected) = remaining.first() {
        return Err(format!("unexpected argument '{unexpected}'"));
    }

    Ok(ParsedArgs {
        positionals: parsed_positionals,
        flags,
    })
}

fn convert_value(value: &str, kind: &ArgType, field_name: &str) -> Result<TypedValue, String> {
    match kind {
        ArgType::String => Ok(TypedValue::String(value.to_string())),
        ArgType::Int => value.parse::<i64>().map(TypedValue::Int).map_err(|_| {
            format!(
                "invalid value for '{field_name}': expected {}, got '{value}' (hint: {})",
                kind.label(),
                kind.hint()
            )
        }),
        ArgType::Bool => match value {
            "true" => Ok(TypedValue::Bool(true)),
            "false" => Ok(TypedValue::Bool(false)),
            _ => Err(format!(
                "invalid value for '{field_name}': expected {}, got '{value}' (hint: {})",
                kind.label(),
                kind.hint()
            )),
        },
        ArgType::Path => Ok(TypedValue::Path(value.to_string())),
        ArgType::Enum(options) => {
            if options.iter().any(|candidate| candidate == &value) {
                Ok(TypedValue::Enum(value.to_string()))
            } else {
                Err(format!(
                    "invalid value for '{field_name}': expected {}, got '{value}' (hint: one of {})",
                    kind.label(),
                    options.join(", ")
                ))
            }
        }
    }
}

fn string_from_parsed(value: &ParsedValue) -> Option<&str> {
    match value {
        ParsedValue::One(inner) => string_from_typed(inner),
        ParsedValue::Many(_) => None,
    }
}

fn int_from_parsed(value: &ParsedValue) -> Option<i64> {
    match value {
        ParsedValue::One(inner) => int_from_typed(inner),
        ParsedValue::Many(_) => None,
    }
}

#[allow(dead_code)]
fn bool_from_parsed(value: &ParsedValue) -> Option<bool> {
    match value {
        ParsedValue::One(inner) => bool_from_typed(inner),
        ParsedValue::Many(_) => None,
    }
}

fn string_from_typed(value: &TypedValue) -> Option<&str> {
    match value {
        TypedValue::String(item) | TypedValue::Path(item) | TypedValue::Enum(item) => {
            Some(item.as_str())
        }
        _ => None,
    }
}

fn int_from_typed(value: &TypedValue) -> Option<i64> {
    match value {
        TypedValue::Int(item) => Some(*item),
        _ => None,
    }
}

#[allow(dead_code)]
fn bool_from_typed(value: &TypedValue) -> Option<bool> {
    match value {
        TypedValue::Bool(item) => Some(*item),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{ArgType, parse};
    use crate::command::{CommandSignature, FlagArg, PositionalArg};

    fn sample_signature() -> CommandSignature {
        CommandSignature::new("sample", "sample command")
            .with_positionals(vec![
                PositionalArg::required("path", ArgType::Path, "target path"),
                PositionalArg::optional("count", ArgType::Int, "line count"),
                PositionalArg::remaining("rest", ArgType::String, "extra items"),
            ])
            .with_flags(vec![
                FlagArg::switch("verbose", Some('v'), "enable verbose output"),
                FlagArg::value(
                    "mode",
                    Some('m'),
                    ArgType::Enum(&["fast", "slow"]),
                    "execution mode",
                ),
                FlagArg::value("enabled", None, ArgType::Bool, "toggle switch"),
            ])
    }

    #[test]
    fn parses_typed_values_for_positionals_and_flags() {
        let parsed = parse(
            &sample_signature(),
            &[
                "src".to_string(),
                "3".to_string(),
                "alpha".to_string(),
                "beta".to_string(),
                "--enabled".to_string(),
                "true".to_string(),
                "-v".to_string(),
                "--mode=fast".to_string(),
            ],
        )
        .expect("typed arguments should parse");

        assert_eq!(parsed.string("path"), Some("src"));
        assert_eq!(parsed.int("count"), Some(3));
        assert_eq!(parsed.strings("rest"), Some(vec!["alpha", "beta"]));
        assert!(parsed.flag_enabled("verbose"));
        assert_eq!(parsed.string("mode"), Some("fast"));
        assert_eq!(parsed.bool("enabled"), Some(true));
    }

    #[test]
    fn rejects_missing_required_arguments() {
        let error = parse(&sample_signature(), &[])
            .expect_err("missing required positional should be rejected");
        assert!(error.contains("missing required argument 'path'"));
    }

    #[test]
    fn rejects_unknown_flags() {
        let error = parse(
            &sample_signature(),
            &["src".to_string(), "--wat".to_string()],
        )
        .expect_err("unknown flags should be rejected");
        assert!(error.contains("unknown flag '--wat'"));
    }

    #[test]
    fn rejects_invalid_typed_values() {
        let error = parse(
            &sample_signature(),
            &["src".to_string(), "not-an-int".to_string()],
        )
        .expect_err("invalid ints should be rejected");
        assert!(error.contains("invalid value for 'count'"));
        assert!(error.contains("expected Int"));
    }
}

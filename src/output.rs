use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    io::Cursor,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputMode {
    Text,
    Json,
    Xml,
}

impl OutputMode {
    pub fn from_env() -> Result<Self, String> {
        Self::from_env_value(env::var("TSH_OUTPUT").ok().as_deref())
    }

    fn from_env_value(value: Option<&str>) -> Result<Self, String> {
        match value {
            None => Ok(Self::Text),
            Some("text") => Ok(Self::Text),
            Some("json") => Ok(Self::Json),
            Some("xml") => Ok(Self::Xml),
            Some(other) => Err(format!(
                "invalid TSH_OUTPUT value '{other}'; expected one of: text, json, xml"
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum OutputValue {
    Null,
    Bool(bool),
    Integer(i64),
    String(String),
    Array(Vec<OutputValue>),
    Object(BTreeMap<String, OutputValue>),
}

impl OutputValue {
    fn as_display_text(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(value) => value.to_string(),
            Self::Integer(value) => value.to_string(),
            Self::String(value) => value.clone(),
            Self::Array(_) | Self::Object(_) => serde_json::to_string(self).unwrap_or_default(),
        }
    }
}

impl From<&str> for OutputValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_string())
    }
}

impl From<String> for OutputValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<i64> for OutputValue {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}

impl From<bool> for OutputValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<Vec<OutputValue>> for OutputValue {
    fn from(value: Vec<OutputValue>) -> Self {
        Self::Array(value)
    }
}

impl From<BTreeMap<String, OutputValue>> for OutputValue {
    fn from(value: BTreeMap<String, OutputValue>) -> Self {
        Self::Object(value)
    }
}

pub type OutputRecord = BTreeMap<String, OutputValue>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Text(String),
    Table(Vec<OutputRecord>),
    Lines(Vec<OutputRecord>),
    Value(OutputValue),
    Nothing,
}

impl Output {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    pub fn render(&self, mode: OutputMode) -> Result<Option<String>, String> {
        match mode {
            OutputMode::Text => Ok(self.render_text()),
            OutputMode::Json => self.render_json().map(Some),
            OutputMode::Xml => self.render_xml().map(Some),
        }
    }

    fn render_text(&self) -> Option<String> {
        match self {
            Self::Text(text) => Some(text.clone()),
            Self::Table(rows) => render_table(rows).map(with_trailing_newline),
            Self::Lines(lines) => render_lines(lines).map(with_trailing_newline),
            Self::Value(value) => Some(with_trailing_newline(value.as_display_text())),
            Self::Nothing => None,
        }
    }

    fn render_json(&self) -> Result<String, String> {
        let rendered = match self {
            Self::Text(text) => serde_json::to_string_pretty(&json!({ "text": text }))
                .map_err(|error| format!("failed to serialize JSON output: {error}"))?,
            Self::Table(rows) => serde_json::to_string_pretty(rows)
                .map_err(|error| format!("failed to serialize JSON output: {error}"))?,
            Self::Lines(lines) => serde_json::to_string_pretty(lines)
                .map_err(|error| format!("failed to serialize JSON output: {error}"))?,
            Self::Value(value) => serde_json::to_string_pretty(value)
                .map_err(|error| format!("failed to serialize JSON output: {error}"))?,
            Self::Nothing => "{}".to_string(),
        };

        Ok(with_trailing_newline(rendered))
    }

    fn render_xml(&self) -> Result<String, String> {
        if matches!(self, Self::Nothing) {
            return Ok("<result/>\n".to_string());
        }

        let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 2);
        write_start(&mut writer, "result")?;

        match self {
            Self::Text(text) => write_text_element(&mut writer, "text", text)?,
            Self::Table(rows) => write_records(&mut writer, "rows", "row", rows)?,
            Self::Lines(lines) => write_records(&mut writer, "lines", "line", lines)?,
            Self::Value(value) => write_root_value(&mut writer, value)?,
            Self::Nothing => {}
        }

        write_end(&mut writer, "result")?;

        let rendered = String::from_utf8(writer.into_inner().into_inner())
            .map_err(|error| format!("failed to build XML output: {error}"))?;

        Ok(with_trailing_newline(rendered))
    }
}

fn render_table(rows: &[OutputRecord]) -> Option<String> {
    if rows.is_empty() {
        return None;
    }

    let columns = collect_columns(rows);
    if columns.is_empty() {
        return None;
    }

    let widths = columns
        .iter()
        .map(|column| {
            let value_width = rows
                .iter()
                .map(|row| {
                    row.get(column)
                        .map(OutputValue::as_display_text)
                        .unwrap_or_default()
                        .len()
                })
                .max()
                .unwrap_or(0);
            column.len().max(value_width)
        })
        .collect::<Vec<_>>();

    let mut lines = Vec::with_capacity(rows.len() + 1);
    lines.push(render_table_row(&columns, &widths, None));

    for row in rows {
        lines.push(render_table_row(&columns, &widths, Some(row)));
    }

    Some(lines.join("\n"))
}

fn render_table_row(columns: &[String], widths: &[usize], row: Option<&OutputRecord>) -> String {
    columns
        .iter()
        .zip(widths.iter())
        .map(|(column, width)| {
            let rendered = match row {
                Some(record) => record
                    .get(column)
                    .map(OutputValue::as_display_text)
                    .unwrap_or_default(),
                None => column.clone(),
            };

            format!("{rendered:<width$}")
        })
        .collect::<Vec<_>>()
        .join("  ")
}

fn render_lines(lines: &[OutputRecord]) -> Option<String> {
    if lines.is_empty() {
        return None;
    }

    Some(
        lines
            .iter()
            .map(render_line_record)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn render_line_record(record: &OutputRecord) -> String {
    if let (Some(OutputValue::Integer(line)), Some(OutputValue::String(content))) =
        (record.get("line"), record.get("content"))
    {
        return format!("{line:>6}  {content}");
    }

    match record.len() {
        0 => String::new(),
        1 => record
            .values()
            .next()
            .map(OutputValue::as_display_text)
            .unwrap_or_default(),
        _ => record
            .iter()
            .map(|(key, value)| format!("{key}={}", value.as_display_text()))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn collect_columns(rows: &[OutputRecord]) -> Vec<String> {
    rows.iter()
        .flat_map(|row| row.keys().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn write_records(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    container_name: &str,
    item_name: &str,
    records: &[OutputRecord],
) -> Result<(), String> {
    write_start(writer, container_name)?;

    for record in records {
        write_start(writer, item_name)?;
        for (key, value) in record {
            write_value(writer, key, value)?;
        }
        write_end(writer, item_name)?;
    }

    write_end(writer, container_name)
}

fn write_value(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    value: &OutputValue,
) -> Result<(), String> {
    match value {
        OutputValue::Null => write_text_element(writer, name, ""),
        OutputValue::Bool(_) | OutputValue::Integer(_) | OutputValue::String(_) => {
            write_text_element(writer, name, &value.as_display_text())
        }
        OutputValue::Array(items) => {
            write_start(writer, name)?;
            for item in items {
                write_value(writer, "item", item)?;
            }
            write_end(writer, name)
        }
        OutputValue::Object(fields) => {
            write_start(writer, name)?;
            for (key, field_value) in fields {
                write_value(writer, key, field_value)?;
            }
            write_end(writer, name)
        }
    }
}

fn write_root_value(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    value: &OutputValue,
) -> Result<(), String> {
    match value {
        OutputValue::Object(fields) => {
            for (key, field_value) in fields {
                write_value(writer, key, field_value)?;
            }
            Ok(())
        }
        other => write_value(writer, "value", other),
    }
}

fn write_text_element(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    value: &str,
) -> Result<(), String> {
    write_start(writer, name)?;
    writer
        .write_event(Event::Text(BytesText::new(value)))
        .map_err(|error| format!("failed to write XML text node '{name}': {error}"))?;
    write_end(writer, name)
}

fn write_start(writer: &mut Writer<Cursor<Vec<u8>>>, name: &str) -> Result<(), String> {
    writer
        .write_event(Event::Start(BytesStart::new(name)))
        .map_err(|error| format!("failed to start XML element '{name}': {error}"))
}

fn write_end(writer: &mut Writer<Cursor<Vec<u8>>>, name: &str) -> Result<(), String> {
    writer
        .write_event(Event::End(BytesEnd::new(name)))
        .map_err(|error| format!("failed to end XML element '{name}': {error}"))
}

fn with_trailing_newline(mut value: String) -> String {
    if !value.ends_with('\n') {
        value.push('\n');
    }
    value
}

#[cfg(test)]
mod tests {
    use super::{Output, OutputMode, OutputRecord, OutputValue};
    use std::collections::BTreeMap;

    #[test]
    fn parses_output_mode_from_known_values() {
        assert_eq!(
            OutputMode::from_env_value(Some("json")).expect("json should parse"),
            OutputMode::Json
        );
        assert_eq!(
            OutputMode::from_env_value(Some("xml")).expect("xml should parse"),
            OutputMode::Xml
        );
        assert_eq!(
            OutputMode::from_env_value(None).expect("default should be text"),
            OutputMode::Text
        );
    }

    #[test]
    fn rejects_unknown_output_mode_from_env() {
        let error = OutputMode::from_env_value(Some("yaml"))
            .expect_err("unknown output mode should be rejected");
        assert!(error.contains("invalid TSH_OUTPUT value"));
    }

    #[test]
    fn renders_text_table_and_nothing_outputs() {
        let mut row = OutputRecord::new();
        row.insert("name".to_string(), OutputValue::from("src"));
        row.insert("type".to_string(), OutputValue::from("dir"));
        row.insert("size".to_string(), OutputValue::Null);

        let table = Output::Table(vec![row]);
        let text = table
            .render(OutputMode::Text)
            .expect("text output should render")
            .expect("table should produce text");
        assert!(text.contains("name"));
        assert!(text.contains("src"));
        assert!(text.ends_with('\n'));

        let json = table
            .render(OutputMode::Json)
            .expect("json output should render")
            .expect("table should produce json");
        assert!(json.contains("\"name\""));
        assert!(json.ends_with('\n'));

        let xml = table
            .render(OutputMode::Xml)
            .expect("xml output should render")
            .expect("table should produce xml");
        assert!(xml.contains("<rows>"));
        assert!(xml.contains("<name>src</name>"));
        assert!(xml.ends_with('\n'));

        let nothing = Output::Nothing;
        assert_eq!(
            nothing
                .render(OutputMode::Text)
                .expect("nothing text render should succeed"),
            None
        );
        assert_eq!(
            nothing
                .render(OutputMode::Json)
                .expect("nothing json render should succeed"),
            Some("{}\n".to_string())
        );
        assert_eq!(
            nothing
                .render(OutputMode::Xml)
                .expect("nothing xml render should succeed"),
            Some("<result/>\n".to_string())
        );
    }

    #[test]
    fn renders_nested_structured_values() {
        let mut inner = BTreeMap::new();
        inner.insert("name".to_string(), OutputValue::from("pwd"));
        inner.insert(
            "examples".to_string(),
            OutputValue::from(vec![
                OutputValue::from("pwd"),
                OutputValue::from("pwd --json"),
            ]),
        );

        let mut outer = BTreeMap::new();
        outer.insert(
            "commands".to_string(),
            OutputValue::from(vec![OutputValue::from(inner)]),
        );

        let output = Output::Value(OutputValue::from(outer));
        let json = output
            .render(OutputMode::Json)
            .expect("json render should succeed")
            .expect("structured value should produce json");
        assert!(json.contains("\"commands\""));
        assert!(json.contains("\"examples\""));

        let xml = output
            .render(OutputMode::Xml)
            .expect("xml render should succeed")
            .expect("structured value should produce xml");
        assert!(xml.contains("<commands>"));
        assert!(xml.contains("<examples>"));
    }
}

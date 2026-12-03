//! Artifacts: typed documents the agent builds in a session's working pane.
//!
//! An artifact is a text, table, list, chart or form the model creates and
//! revises through its tools. Each write bumps `version`, so an update that
//! started from an older version is refused instead of losing someone's edit.
//! A message points at an artifact with a `PartBody::Artifact` part, and a
//! submitted form reaches the agent as a `PartBody::FormSubmission` part.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use systemprompt_identifiers::ArtifactId;
use systemprompt_identifiers::engine::{MessageId, SessionId};

/// One artifact as stored. Times are Unix milliseconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: ArtifactId,
    pub session_id: SessionId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
    pub title: String,
    pub version: u32,
    pub body: ArtifactBody,
    pub created: i64,
    pub updated: i64,
}

impl Artifact {
    pub const fn kind(&self) -> ArtifactKind {
        self.body.kind()
    }
}

/// What an artifact holds.
///
/// The serde tag `type` names the kind: Markdown text,
/// a table whose rows hold one cell per column in column order, a list, a chart
/// of named series, or a form the person fills in and submits to the agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ArtifactBody {
    Text {
        markdown: String,
    },
    Table {
        columns: Vec<TableColumn>,
        rows: Vec<Vec<Cell>>,
    },
    List {
        items: Vec<ListItem>,
    },
    Chart {
        kind: ChartKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x_label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y_label: Option<String>,
        series: Vec<Series>,
    },
    Form {
        fields: Vec<FormField>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        submit_label: Option<String>,
    },
}

impl ArtifactBody {
    pub const fn kind(&self) -> ArtifactKind {
        match self {
            Self::Text { .. } => ArtifactKind::Text,
            Self::Table { .. } => ArtifactKind::Table,
            Self::List { .. } => ArtifactKind::List,
            Self::Chart { .. } => ArtifactKind::Chart,
            Self::Form { .. } => ArtifactKind::Form,
        }
    }

    // JSON: the body's JSON Schema with every subschema inlined, so a tool can
    // place it inside its own input schema.
    pub fn input_schema() -> Value {
        let generator = SchemaSettings::draft2020_12()
            .with(|settings| settings.inline_subschemas = true)
            .into_generator();
        let mut schema = serde_json::to_value(generator.into_root_schema_for::<Self>())
            .unwrap_or(Value::Bool(true));
        if let Value::Object(map) = &mut schema {
            map.remove("$schema");
            map.remove("title");
        }
        schema
    }
}

/// The kind of an artifact, as its body's tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Text,
    Table,
    List,
    Chart,
    Form,
}

impl ArtifactKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Table => "table",
            Self::List => "list",
            Self::Chart => "chart",
            Self::Form => "form",
        }
    }
}

/// A table column. `key` is a stable name, `label` the heading shown;
/// `numeric` columns align right and sort as numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TableColumn {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub numeric: bool,
}

/// One table cell or form value: a string, a number, a boolean or null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Cell {
    Text(String),
    Number(f64),
    Bool(bool),
    Empty,
}

/// One list entry. `done` is absent for a plain list and set for a checklist.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ListItem {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

/// How a chart draws its series.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChartKind {
    Bar,
    Line,
    Pie,
}

/// A named series of points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Series {
    pub name: String,
    pub points: Vec<Point>,
}

/// One labelled value of a series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Point {
    pub label: String,
    pub value: f64,
}

/// One input of a form. `key` names the value in the submission.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FormField {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
}

/// The input a form field shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldKind {
    Text,
    Multiline,
    Number,
    Select { options: Vec<String> },
    Checkbox,
}

/// The values a person submitted from one version of a form artifact.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FormSubmission {
    pub artifact_id: ArtifactId,
    pub version: u32,
    pub values: Vec<FormValue>,
}

/// One submitted value, keyed by its field's `key`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FormValue {
    pub key: String,
    pub value: Cell,
}

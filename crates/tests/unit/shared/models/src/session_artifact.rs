use serde_json::json;
use systemprompt_models::session::{
    ArtifactBody, ArtifactId, ArtifactKind, Cell, ChartKind, FieldKind, FormField, FormSubmission,
    FormValue, ListItem, PartBody, Point, Series, TableColumn,
};

fn round_trip(body: &ArtifactBody) -> serde_json::Value {
    let value = serde_json::to_value(body).unwrap();
    let back: ArtifactBody = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(&back, body);
    value
}

#[test]
fn text_round_trips() {
    let body = ArtifactBody::Text {
        markdown: "# Plan".into(),
    };
    assert_eq!(
        round_trip(&body),
        json!({"type": "text", "markdown": "# Plan"})
    );
    assert_eq!(body.kind(), ArtifactKind::Text);
}

#[test]
fn table_round_trips_every_cell_shape() {
    let body = ArtifactBody::Table {
        columns: vec![TableColumn {
            key: "region".into(),
            label: "Region".into(),
            numeric: false,
        }],
        rows: vec![vec![
            Cell::Text("EMEA".into()),
            Cell::Number(12.5),
            Cell::Bool(true),
            Cell::Empty,
        ]],
    };
    let value = round_trip(&body);
    assert_eq!(value["rows"], json!([["EMEA", 12.5, true, null]]));
    assert_eq!(body.kind().as_str(), "table");
}

#[test]
fn cells_read_untagged_json() {
    let cells: Vec<Cell> = serde_json::from_value(json!(["a", 3, false, null])).unwrap();
    assert_eq!(
        cells,
        vec![
            Cell::Text("a".into()),
            Cell::Number(3.0),
            Cell::Bool(false),
            Cell::Empty
        ]
    );
}

#[test]
fn list_round_trips_and_defaults_optional_fields() {
    let body = ArtifactBody::List {
        items: vec![ListItem {
            title: "ship".into(),
            detail: Some("friday".into()),
            done: Some(false),
        }],
    };
    round_trip(&body);
    let bare: ArtifactBody =
        serde_json::from_value(json!({"type": "list", "items": [{"title": "a"}]})).unwrap();
    assert_eq!(
        bare,
        ArtifactBody::List {
            items: vec![ListItem {
                title: "a".into(),
                detail: None,
                done: None,
            }],
        }
    );
}

#[test]
fn chart_round_trips() {
    let body = ArtifactBody::Chart {
        kind: ChartKind::Line,
        x_label: Some("Quarter".into()),
        y_label: None,
        series: vec![Series {
            name: "Revenue".into(),
            points: vec![Point {
                label: "Q1".into(),
                value: 4.2,
            }],
        }],
    };
    let value = round_trip(&body);
    assert_eq!(value["kind"], "line");
    assert!(value.get("y_label").is_none());
}

#[test]
fn form_round_trips_every_field_kind() {
    let field = |key: &str, kind: FieldKind| FormField {
        key: key.into(),
        label: key.into(),
        kind,
        required: true,
        placeholder: None,
    };
    let body = ArtifactBody::Form {
        fields: vec![
            field("a", FieldKind::Text),
            field("b", FieldKind::Multiline),
            field("c", FieldKind::Number),
            field(
                "d",
                FieldKind::Select {
                    options: vec!["x".into(), "y".into()],
                },
            ),
            field("e", FieldKind::Checkbox),
        ],
        submit_label: Some("Send".into()),
    };
    let value = round_trip(&body);
    assert_eq!(
        value["fields"][3]["kind"],
        json!({"type": "select", "options": ["x", "y"]})
    );
    assert_eq!(value["fields"][4]["kind"], json!({"type": "checkbox"}));
}

#[test]
fn submissions_round_trip() {
    let submission = FormSubmission {
        artifact_id: ArtifactId::new("art-1"),
        version: 2,
        values: vec![FormValue {
            key: "email".into(),
            value: Cell::Text("a@b.c".into()),
        }],
    };
    let value = serde_json::to_value(&submission).unwrap();
    let back: FormSubmission = serde_json::from_value(value).unwrap();
    assert_eq!(back, submission);
}

#[test]
fn the_artifact_part_has_its_own_kind() {
    let part = PartBody::Artifact {
        artifact_id: ArtifactId::new("art-1"),
        kind: ArtifactKind::Chart,
        title: "Sales".into(),
        version: 3,
    };
    assert_eq!(part.kind(), "artifact");
    let value = serde_json::to_value(&part).unwrap();
    assert_eq!(value["type"], "artifact");
    assert_eq!(value["kind"], "chart");
    assert_eq!(serde_json::from_value::<PartBody>(value).unwrap(), part);
}

#[test]
fn the_form_submission_part_has_its_own_kind() {
    let part = PartBody::FormSubmission {
        artifact_id: ArtifactId::new("art-1"),
        version: 2,
        values: vec![
            FormValue {
                key: "email".into(),
                value: Cell::Text("a@b.c".into()),
            },
            FormValue {
                key: "seats".into(),
                value: Cell::Number(3.0),
            },
        ],
    };
    assert_eq!(part.kind(), "form_submission");
    assert_eq!(part.kind(), PartBody::FORM_SUBMISSION);
    let value = serde_json::to_value(&part).unwrap();
    assert_eq!(value["type"], "form_submission");
    assert_eq!(value["artifact_id"], "art-1");
    assert_eq!(value["values"][1], json!({"key": "seats", "value": 3.0}));
    assert_eq!(serde_json::from_value::<PartBody>(value).unwrap(), part);
}

#[test]
fn the_input_schema_is_inlined() {
    let schema = ArtifactBody::input_schema();
    let text = schema.to_string();
    assert!(!text.contains("$ref"));
    assert!(schema.get("$schema").is_none());
}

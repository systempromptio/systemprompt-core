use serde_json::json;
use systemprompt_engine::prompt::engine_tools::{
    check_questions, question_schema, skill_content, skill_schema, task_schema,
};
use systemprompt_engine::run::{Question, QuestionOption};

#[test]
fn task_schema_lists_agents_when_known() {
    let schema = task_schema(&["general", "explore"]);
    assert_eq!(
        schema["properties"]["agent"]["enum"],
        json!(["general", "explore"])
    );
    assert_eq!(
        schema["required"],
        json!(["description", "prompt", "agent"])
    );
    assert!(
        task_schema(&[])["properties"]["agent"]
            .get("enum")
            .is_none()
    );
}

#[test]
fn skill_schema_lists_skills_when_known() {
    assert_eq!(
        skill_schema(&["pdf"])["properties"]["name"]["enum"],
        json!(["pdf"])
    );
    assert!(
        skill_schema(&[])["properties"]["name"]
            .get("enum")
            .is_none()
    );
}

#[test]
fn question_schema_bounds_questions_and_options() {
    let schema = question_schema();
    let questions = &schema["properties"]["questions"];
    assert_eq!(questions["minItems"], json!(1));
    assert_eq!(questions["maxItems"], json!(4));
    let options = &questions["items"]["properties"]["options"];
    assert_eq!(options["minItems"], json!(0));
    assert_eq!(options["maxItems"], json!(4));
    let free_text = &questions["items"]["properties"]["free_text"];
    assert_eq!(free_text["type"], json!("boolean"));
}

fn question(options: usize, free_text: bool) -> Question {
    Question {
        question: "What is your email address?".to_owned(),
        header: "Email".to_owned(),
        options: (0..options)
            .map(|index| QuestionOption {
                label: format!("option {index}"),
                description: String::new(),
            })
            .collect(),
        multiple: false,
        free_text,
    }
}

#[test]
fn free_text_question_with_no_options_is_accepted() {
    assert_eq!(check_questions(&[question(0, true)]), Ok(()));
}

#[test]
fn free_text_question_with_one_option_is_accepted() {
    assert_eq!(check_questions(&[question(1, true)]), Ok(()));
}

#[test]
fn free_text_question_with_too_many_options_is_refused() {
    let error = check_questions(&[question(5, true)]).unwrap_err();
    assert!(error.contains("at most 4"), "{error}");
}

#[test]
fn choice_question_with_one_option_is_refused_with_the_fix() {
    let error = check_questions(&[question(1, false)]).unwrap_err();
    assert!(error.contains("has 1 options"), "{error}");
    assert!(error.contains("give 2 to 4 options"), "{error}");
    assert!(error.contains("set free_text to true"), "{error}");
}

#[test]
fn choice_question_with_two_options_is_accepted() {
    assert_eq!(check_questions(&[question(2, false)]), Ok(()));
}

#[test]
fn skill_content_names_the_base_directory() {
    let text = skill_content("pdf", r"C:\skills\pdf", "\nUse pypdf.\n");
    assert!(text.contains(r"C:\skills\pdf"));
    assert!(text.ends_with("Use pypdf."));
}

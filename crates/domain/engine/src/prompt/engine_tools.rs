//! Descriptions and input schemas of the tools the engine implements itself:
//! `task`, `skill`, `question` and `plan_present`.
//!
//! Copyright (c) systemprompt.io — Business Source License 1.1.
//! See <https://systemprompt.io> for licensing details.

use serde_json::{Value, json};

use systemprompt_models::session::run::Question;

pub const TASK_DESCRIPTION: &str = r"Start a subagent that carries out a task on its own and returns a report. The available subagents are listed in the system prompt under Subagents; choose one by name in agent.
Good uses: a broad search of unfamiliar code, research that would fill your context with material you will not need afterwards, and independent parts of a larger job. Independent tasks run in parallel when you start them in the same turn.
Do it yourself instead when it takes one or two calls, such as reading a known file or a single search.
The subagent knows nothing of this conversation. Write prompt as a complete brief: the goal, what is already known, the relevant paths, constraints, whether it may change files, and what its report should contain. Only its final message comes back to you, and the user does not see it, so pass on what matters.";

// JSON: the task tool input schema sent to the model provider verbatim.
pub fn task_schema(agent_names: &[&str]) -> Value {
    let mut agent = json!({
        "type": "string",
        "description": "Name of the subagent to run, from the Subagents list."
    });
    if !agent_names.is_empty() {
        agent["enum"] = json!(agent_names);
    }
    json!({
        "type": "object",
        "properties": {
            "description": {
                "type": "string",
                "description": "A short label for the task, three to six words, shown to the user."
            },
            "prompt": {
                "type": "string",
                "description": "The full brief for the subagent."
            },
            "agent": agent
        },
        "required": ["description", "prompt", "agent"],
        "additionalProperties": false
    })
}

pub const SKILL_DESCRIPTION: &str = r"Load a skill: packaged instructions, sometimes with scripts and reference files, for a particular kind of task. The available skills are listed in the system prompt under Skills, each with a description of when it applies.
When a task matches a skill's description, load the skill before you start and follow its instructions. A loaded skill stays in the conversation, so load each one only once. Files a skill mentions are relative to the base directory given with its text.";

// JSON: the skill tool input schema sent to the model provider verbatim.
pub fn skill_schema(skill_names: &[&str]) -> Value {
    let mut name = json!({
        "type": "string",
        "description": "Name of the skill to load, exactly as listed."
    });
    if !skill_names.is_empty() {
        name["enum"] = json!(skill_names);
    }
    json!({
        "type": "object",
        "properties": { "name": name },
        "required": ["name"],
        "additionalProperties": false
    })
}

pub fn skill_content(name: &str, base_directory: &str, body: &str) -> String {
    format!(
        "Skill {name} is loaded. Its base directory is {base_directory}; paths in the skill are relative to it.\n\n{}",
        body.trim()
    )
}

pub const PLAN_DESCRIPTION: &str = r"Present your plan to the user and wait for their decision. This is the only way to hand over a plan: never write it as a reply.
Call it once the investigation is done and every choice that changes the plan is settled. Give the whole plan each time, also when you revise it.
If the user accepts, plan mode ends and the work continues in the same run. If they ask for changes, their words come back to you: revise the plan and present it again.";

pub const PLAN_TITLE_MAX: usize = 80;

// JSON: the plan tool input schema sent to the model provider verbatim.
pub fn plan_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "title": {
                "type": "string",
                "description": format!("What the plan achieves, in a few words, at most {PLAN_TITLE_MAX} characters.")
            },
            "plan": {
                "type": "string",
                "description": "The whole plan in Markdown: the goal in one line, the steps in order with what each touches, the risks, and how the result will be verified. Do not repeat the title as a heading."
            }
        },
        "required": ["title", "plan"],
        "additionalProperties": false
    })
}

pub const QUESTION_MAX_QUESTIONS: usize = 4;
pub const QUESTION_MIN_OPTIONS: usize = 2;
pub const QUESTION_MAX_OPTIONS: usize = 4;

pub const QUESTION_DESCRIPTION: &str = r#"Ask the user one to four questions and wait for the answers.
A multiple-choice question offers two to four options. For an open question whose answer the user types, such as a name, an email address or a path, set free_text to true; it may then offer zero to four options as suggestions. Never add an "Other" option.
Use it when you need a decision or preference only the user can give, when the request is ambiguous in a way that changes the result, or to confirm a risky step. Do not use it for things you can find out yourself or to ask leave for routine steps.
Put the option you recommend first and end its label with "(recommended)". Group related questions into one call rather than asking them one at a time."#;

// JSON: the question tool input schema sent to the model provider verbatim.
pub fn question_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "questions": {
                "type": "array",
                "minItems": 1,
                "maxItems": QUESTION_MAX_QUESTIONS,
                "items": {
                    "type": "object",
                    "properties": {
                        "question": {
                            "type": "string",
                            "description": "The full question, ending with a question mark."
                        },
                        "header": {
                            "type": "string",
                            "description": "A very short label for the question, at most 12 characters, such as Database or Scope."
                        },
                        "options": {
                            "type": "array",
                            "description": "Two to four choices; zero to four suggestions when free_text is true.",
                            "minItems": 0,
                            "maxItems": QUESTION_MAX_OPTIONS,
                            "items": {
                                "type": "object",
                                "properties": {
                                    "label": {
                                        "type": "string",
                                        "description": "The choice, in one to five words."
                                    },
                                    "description": {
                                        "type": "string",
                                        "description": "What choosing it means, or its trade-off."
                                    }
                                },
                                "required": ["label", "description"],
                                "additionalProperties": false
                            }
                        },
                        "multiple": {
                            "type": "boolean",
                            "description": "True when the user may pick more than one option."
                        },
                        "free_text": {
                            "type": "boolean",
                            "description": "True for an open question the user answers by typing, such as a name or an email address."
                        }
                    },
                    "required": ["question", "header", "options"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["questions"],
        "additionalProperties": false
    })
}

/// Why a question call breaks the question tool's limits. The Display text
/// tells the model how to fix the call.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum QuestionCallError {
    #[error("ask between 1 and {QUESTION_MAX_QUESTIONS} questions")]
    QuestionCount { count: usize },
    #[error(
        "\"{question}\" has {count} options; a free_text question offers at most {QUESTION_MAX_OPTIONS}"
    )]
    TooManySuggestions { question: String, count: usize },
    #[error(
        "\"{question}\" has {count} options; give {QUESTION_MIN_OPTIONS} to {QUESTION_MAX_OPTIONS} options, or set free_text to true so the user types the answer (then 0 to {QUESTION_MAX_OPTIONS} options are allowed)"
    )]
    OptionCount { question: String, count: usize },
}

pub fn check_questions(questions: &[Question]) -> Result<(), QuestionCallError> {
    let count = questions.len();
    if count == 0 || count > QUESTION_MAX_QUESTIONS {
        return Err(QuestionCallError::QuestionCount { count });
    }
    questions.iter().try_for_each(check_options)
}

fn check_options(question: &Question) -> Result<(), QuestionCallError> {
    let count = question.options.len();
    if question.free_text {
        if count > QUESTION_MAX_OPTIONS {
            return Err(QuestionCallError::TooManySuggestions {
                question: question.question.clone(),
                count,
            });
        }
        return Ok(());
    }
    if (QUESTION_MIN_OPTIONS..=QUESTION_MAX_OPTIONS).contains(&count) {
        return Ok(());
    }
    Err(QuestionCallError::OptionCount {
        question: question.question.clone(),
        count,
    })
}

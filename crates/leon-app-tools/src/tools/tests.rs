use serde_json::{Value, json};

use super::{ToolError, list, parse};

#[test]
fn every_listed_tool_parses_its_required_arguments() {
    // Absolute on every system (`/repo` is not on Windows).
    let repo = std::env::temp_dir().join("repo");
    let samples = json!({
        "agent": "coder", "prompt": "do it", "conversation": 3, "text": "more",
        "title": "Title", "path": repo, "url": "https://github.com/acme/api/issues/1",
        "when": "Once QA is green", "what": "Merge", "todo": 4,
        "kind": "record", "line": "Released", "source": "CHANGELOG.md",
        "questions": [{ "title": "Which database?" }],
    });
    let tools = list(true)["tools"].as_array().cloned().unwrap_or_default();
    assert_eq!(tools.len(), 12);
    for tool in tools {
        let name = tool["name"].as_str().unwrap_or_default();
        let mut arguments = json!({});
        for key in tool["inputSchema"]["required"].as_array().unwrap() {
            let key = key.as_str().unwrap();
            arguments[key] = samples[key].clone();
        }
        assert!(
            parse(name, &arguments, true).is_ok(),
            "{name} with {arguments}"
        );
    }
}

#[test]
fn bad_arguments_say_what_is_wrong() {
    let cases: &[(&str, Value, &str)] = &[
        (
            "start_agent",
            json!({ "agent": 3, "prompt": "p" }),
            "`agent` must be a string",
        ),
        (
            "start_agent",
            json!({ "agent": "a", "prompt": 3 }),
            "`prompt` is required",
        ),
        (
            "start_agent",
            json!({ "agent": "a", "prompt": "p", "working_directory": "rel" }),
            "`working_directory` must be an absolute path",
        ),
        (
            "message_agent",
            json!({ "conversation": " ", "text": "t" }),
            "`conversation` is required",
        ),
        ("link_github", json!({}), "`url` is required"),
        (
            "link_github",
            json!({ "url": "u", "after": "https://github.com/acme/api/pull/1" }),
            "`after` must be a list of strings",
        ),
        (
            "link_github",
            json!({ "url": "u", "after": [1] }),
            "`after` must be a list of strings",
        ),
        (
            "message_agent",
            json!({ "conversation": 3 }),
            "`text` is required",
        ),
        ("rename_flow", json!("title"), "`title` is required"),
        ("rename_flow", Value::Null, "`title` is required"),
        (
            "set_working_directory",
            json!({ "path": "src" }),
            "`path` must be an absolute path",
        ),
    ];
    for (name, arguments, expected) in cases {
        match parse(name, arguments, false) {
            Err(ToolError::Arguments(message)) => {
                assert!(message.contains(expected), "{name} {arguments}: {message}");
            }
            other => panic!("{name} {arguments}: {other:?}"),
        }
    }
}

#[test]
fn a_left_out_null_or_blank_agent_working_directory_or_continues_means_none() {
    for value in [None, Some(Value::Null), Some(json!("")), Some(json!(" "))] {
        let mut arguments = json!({ "prompt": "p" });
        if let Some(value) = value {
            arguments["agent"] = value.clone();
            arguments["working_directory"] = value.clone();
            arguments["continues"] = value;
        }
        assert_eq!(
            parse("start_agent", &arguments, false),
            Ok(leon_core::ports::AppToolCall::StartAgent {
                agent: None,
                prompt: "p".to_owned(),
                working_directory: None,
                for_user: false,
                continues: None,
            }),
            "{arguments}"
        );
    }
}

/// The conversation a new one carries on is named as for
/// `message_agent`: its name, or its id as text or as a number.
#[test]
fn continues_takes_a_name_or_an_id() {
    let cases: &[(Value, Result<Option<&str>, &str>)] = &[
        (json!("coder 2"), Ok(Some("coder 2"))),
        (json!("14"), Ok(Some("14"))),
        (json!(14), Ok(Some("14"))),
        (json!(true), Err("`continues` must be a string")),
    ];
    for (value, expected) in cases {
        let parsed = parse(
            "start_agent",
            &json!({ "prompt": "p", "continues": value }),
            false,
        );
        match (parsed, expected) {
            (Ok(leon_core::ports::AppToolCall::StartAgent { continues, .. }), Ok(name)) => {
                assert_eq!(continues.as_deref(), *name, "{value}");
            }
            (Err(ToolError::Arguments(message)), Err(wanted)) => {
                assert!(message.contains(wanted), "{value}: {message}");
            }
            (other, _) => panic!("{value}: {other:?}"),
        }
    }
}

/// `after` left out leaves the marks; a list, even empty, replaces them
/// (GH-10).
#[test]
fn link_github_takes_what_comes_before() {
    let url = "https://github.com/acme/api/pull/2";
    let cases: &[(Value, Option<Vec<&str>>)] = &[
        (json!({ "url": url }), None),
        (json!({ "url": url, "after": null }), None),
        (json!({ "url": url, "after": [] }), Some(vec![])),
        (
            json!({ "url": url, "after": ["https://github.com/acme/api/pull/1"] }),
            Some(vec!["https://github.com/acme/api/pull/1"]),
        ),
    ];
    for (arguments, after) in cases {
        assert_eq!(
            parse("link_github", arguments, false),
            Ok(leon_core::ports::AppToolCall::LinkGithub {
                url: url.to_owned(),
                after: after
                    .as_ref()
                    .map(|a| a.iter().map(|s| (*s).to_owned()).collect()),
            }),
            "{arguments}"
        );
    }
}

#[test]
fn unknown_tool() {
    assert_eq!(
        parse("delete_everything", &json!({}), false),
        Err(ToolError::Unknown)
    );
}

//! Host tests of `ask`'s command-line and own-directory configuration parser (`ask/src/config.rs`, 260-AGT-0002):
//! profile round-tripping, command-line API key refusals (MC-10.3, MC-11.9), quoting and query overrides.
extern crate alloc;
#[path = "../ask/src/config.rs"]
#[allow(dead_code)]
mod config;

use config::{parse_command, split_words, valid_name, Command, ConfigFile, EXIT_SECURITY_REFUSED, EXIT_USAGE};

fn words(text: &str) -> Vec<String> {
    split_words(text).unwrap()
}

#[test]
fn raw_api_keys_on_command_line_are_refused() {
    let err = parse_command(&words("key set anthropic sk-ant-raw-secret")).unwrap_err();
    assert_eq!(err.0, EXIT_SECURITY_REFUSED);
    assert!(err.1.contains("(MC-10.3, MC-11.9)"), "{}", err.1);

    let err2 = parse_command(&words("--api-key sk-secret hello")).unwrap_err();
    assert_eq!(err2.0, EXIT_SECURITY_REFUSED);
    assert!(err2.1.contains("(MC-10.3, MC-11.9)"));

    let err3 = parse_command(&words("config set anth --api-key sk-secret")).unwrap_err();
    assert_eq!(err3.0, EXIT_SECURITY_REFUSED);
    assert!(err3.1.contains("(MC-10.3, MC-11.9)"));

    // Passing a key-like string with invalid characters or over 32 bytes to -k is also rejected.
    let long_key = format!("-k {} hello", "x".repeat(40));
    assert_eq!(parse_command(&words(&long_key)).unwrap_err().0, EXIT_USAGE);
}

#[test]
fn key_and_config_subcommands_parse_cleanly() {
    assert_eq!(parse_command(&words("key set anthropic")).unwrap(), Command::KeySet { name: "anthropic".into() });
    assert_eq!(parse_command(&words("key list")).unwrap(), Command::KeyList);
    assert_eq!(parse_command(&words("key delete gemini")).unwrap(), Command::KeyDelete { name: "gemini".into() });

    let cmd = parse_command(&words(
        "config set claude --format anthropic --url https://api.anthropic.com/v1/messages --model claude-user-chosen --key anthropic --version 2023-06-01 --max-tokens 2048 --default"
    )).unwrap();
    match cmd {
        Command::ConfigSet(cs) => {
            assert_eq!(cs.name, "claude");
            assert_eq!(cs.format.as_deref(), Some("anthropic"));
            assert_eq!(cs.url.as_deref(), Some("https://api.anthropic.com/v1/messages"));
            assert_eq!(cs.model.as_deref(), Some("claude-user-chosen"));
            assert_eq!(cs.key_name, Some(Some("anthropic".into())));
            assert_eq!(cs.version.as_deref(), Some("2023-06-01"));
            assert_eq!(cs.max_tokens, Some(2048));
            assert!(cs.make_default);
        }
        other => panic!("unexpected {:?}", other),
    }
}

#[test]
fn query_options_and_double_dash_prompt() {
    let cmd = parse_command(&words("-p openai -m custom-gpt -s 'Answer concisely.' -q --retries 3 --max-time 45 -- -n not-a-flag world")).unwrap();
    match cmd {
        Command::Query(q) => {
            assert_eq!(q.provider.as_deref(), Some("openai"));
            assert_eq!(q.model.as_deref(), Some("custom-gpt"));
            assert_eq!(q.system.as_deref(), Some("Answer concisely."));
            assert!(q.quiet);
            assert_eq!(q.retries, 3);
            assert_eq!(q.max_time_secs, 45);
            assert_eq!(q.prompt.as_deref(), Some("-n not-a-flag world"));
        }
        other => panic!("unexpected {:?}", other),
    }
}

#[test]
fn config_file_roundtrip_and_lookup() {
    let mut cfg = ConfigFile::default();
    {
        let p = cfg.ensure_profile("anthropic").unwrap();
        p.format = "anthropic".into();
        p.url = "https://api.anthropic.com/v1/messages".into();
        p.model = "claude-chosen".into();
        p.key_name = Some("anthropic".into());
        p.version = "2023-06-01".into();
        p.max_tokens = 4096;
    }
    {
        let p = cfg.ensure_profile("local").unwrap();
        p.format = "openai-chat".into();
        p.url = "https://127.0.0.1:8443/v1/chat/completions".into();
        p.model = "local-qwen".into();
        p.key_name = None;
        p.version = "v1".into();
        p.max_tokens = 1024;
    }
    cfg.default_profile = Some("anthropic".into());

    let encoded = cfg.encode();
    let decoded = ConfigFile::parse(&encoded).unwrap();
    assert_eq!(decoded, cfg);
    assert_eq!(decoded.get_profile(None).unwrap().name, "anthropic");
    assert_eq!(decoded.get_profile(Some("local")).unwrap().key_name, None);
    assert!(decoded.get_profile(Some("missing")).is_err());

    assert!(valid_name("anthropic_1.test-key"));
    assert!(!valid_name(""));
    assert!(!valid_name("bad/name"));
    assert!(!valid_name("bad space"));
}

#[test]
fn models_count_and_nnd_subcommands_parse_cleanly() {
    match parse_command(&words("models -p claude model-id-1")).unwrap() {
        Command::Models(q) => {
            assert_eq!(q.provider.as_deref(), Some("claude"));
            assert_eq!(q.prompt.as_deref(), Some("model-id-1"));
        }
        other => panic!("unexpected {:?}", other),
    }

    match parse_command(&words("models -f nnd")).unwrap() {
        Command::Models(q) => {
            assert_eq!(q.format.as_deref(), Some("nnd"));
            assert_eq!(q.prompt, None);
        }
        other => panic!("unexpected {:?}", other),
    }

    match parse_command(&words("count -p gpt -s 'Short.' 'How many tokens?'")).unwrap() {
        Command::Count(q) => {
            assert_eq!(q.provider.as_deref(), Some("gpt"));
            assert_eq!(q.system.as_deref(), Some("Short."));
            assert_eq!(q.prompt.as_deref(), Some("How many tokens?"));
        }
        other => panic!("unexpected {:?}", other),
    }
}

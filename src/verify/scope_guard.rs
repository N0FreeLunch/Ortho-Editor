use std::io::{self, IsTerminal, Write};

use serde::Serialize;

/// Target scope parameters for verification CLIs that support both single-fixture
/// checks and multi-save corpus scans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CorpusScopeRequest<'a> {
    pub tool_name: &'a str,
    pub fixture: Option<&'a str>,
    pub fixture_flag: &'a str,
    pub corpus_dir: Option<&'a str>,
    pub default_corpus_dir: &'a str,
    pub allow_full_corpus: bool,
    pub json_mode: bool,
    pub is_tty: bool,
}

/// Pure decision returned by [`evaluate_corpus_scope`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeDecision {
    Proceed {
        notice: Option<String>,
    },
    PromptInteractive {
        prompt: String,
    },
    Reject {
        exit_code: i32,
        json_body: String,
        stderr_text: String,
    },
}

#[derive(Serialize)]
struct ScopeErrorJson<'a> {
    status: &'static str,
    tool: &'a str,
    error: &'a str,
    message: String,
    hint: String,
}

/// Evaluates whether a verification CLI should proceed immediately, prompt an
/// interactive user, or fail fast before scanning a multi-save corpus.
pub fn evaluate_corpus_scope(req: &CorpusScopeRequest<'_>) -> ScopeDecision {
    if req.fixture.is_some() || req.corpus_dir.is_some() {
        return ScopeDecision::Proceed { notice: None };
    }

    if req.allow_full_corpus {
        return ScopeDecision::Proceed {
            notice: Some(format!(
                "Notice ({}): running in full-corpus mode on '{}' (this may take several minutes in debug builds). Use {} <PATH> for 1-2s target checks.",
                req.tool_name, req.default_corpus_dir, req.fixture_flag
            )),
        };
    }

    let hint = format!(
        "Use {} <PATH> for a single save, --corpus-dir <DIR> for a bounded directory, or pass --full-corpus / --yes to confirm a full-corpus scan.",
        req.fixture_flag
    );

    if req.json_mode || !req.is_tty {
        let message = format!(
            "No {} or --corpus-dir specified; default full-corpus scan of '{}' requires --full-corpus (or --yes) in non-interactive/--json mode because scanning all saves can take several minutes.",
            req.fixture_flag, req.default_corpus_dir
        );
        let payload = ScopeErrorJson {
            status: "error",
            tool: req.tool_name,
            error: "missing_target_scope",
            message: message.clone(),
            hint: hint.clone(),
        };
        let json_body = serde_json::to_string_pretty(&payload)
            .unwrap_or_else(|_| format!("{{\"status\":\"error\",\"error\":\"missing_target_scope\",\"message\":\"{message}\"}}"));
        let stderr_text = format!("Error ({}): {message}\nHint: {hint}", req.tool_name);
        return ScopeDecision::Reject {
            exit_code: 64,
            json_body,
            stderr_text,
        };
    }

    ScopeDecision::PromptInteractive {
        prompt: format!(
            "Warning ({}): no {} or --corpus-dir specified.\nDefault full-corpus mode scans '{}' and may take several minutes in debug builds.\nDo you really need a full-corpus scan? Use {} <PATH> for fast target checks, or continue now? [y/N]: ",
            req.tool_name, req.fixture_flag, req.default_corpus_dir, req.fixture_flag
        ),
    }
}

/// Parses an interactive confirmation response (`y` / `yes`, case-insensitive).
pub fn parse_confirmation_answer(input: &str) -> bool {
    matches!(input.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Enforces [`evaluate_corpus_scope`] on live `stdin`/`stdout`/`stderr`, exiting
/// cleanly with code 64 when rejected or aborted by the user.
pub fn enforce_corpus_scope_or_exit(
    tool_name: &str,
    fixture: Option<&str>,
    fixture_flag: &str,
    corpus_dir: Option<&str>,
    default_corpus_dir: &str,
    allow_full_corpus: bool,
    json_mode: bool,
) {
    let is_tty = io::stdin().is_terminal() && io::stderr().is_terminal();
    let req = CorpusScopeRequest {
        tool_name,
        fixture,
        fixture_flag,
        corpus_dir,
        default_corpus_dir,
        allow_full_corpus,
        json_mode,
        is_tty,
    };

    match evaluate_corpus_scope(&req) {
        ScopeDecision::Proceed { notice } => {
            if let Some(msg) = notice {
                eprintln!("{msg}");
            }
        }
        ScopeDecision::Reject {
            exit_code,
            json_body,
            stderr_text,
        } => {
            if json_mode {
                println!("{json_body}");
            } else {
                eprintln!("{stderr_text}");
            }
            std::process::exit(exit_code);
        }
        ScopeDecision::PromptInteractive { prompt } => {
            eprint!("{prompt}");
            let _ = io::stderr().flush();
            let mut answer = String::new();
            if io::stdin().read_line(&mut answer).is_err() || !parse_confirmation_answer(&answer) {
                eprintln!(
                    "Aborted. Re-run with {fixture_flag} <PATH> for a single save or --full-corpus to skip this prompt."
                );
                std::process::exit(64);
            }
        }
    }
}

/// Rejects an unrecognized flag or unexpected positional argument in English with
/// a self-healing hint suggesting the target fixture flag.
pub fn reject_unknown_arg(tool_name: &str, arg: &str, fixture_flag: &str, json_mode: bool) -> ! {
    let message = format!("Unknown or unexpected argument '{arg}'.");
    let hint =
        format!("Did you mean `{fixture_flag} {arg}`? Run with --help to see supported options.");
    if json_mode {
        let payload = ScopeErrorJson {
            status: "error",
            tool: tool_name,
            error: "invalid_argument",
            message,
            hint,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).unwrap_or_else(|_| {
                "{\"status\":\"error\",\"error\":\"invalid_argument\"}".to_string()
            })
        );
    } else {
        eprintln!("Error ({tool_name}): {message}\nHint: {hint}");
    }
    std::process::exit(64);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_req<'a>() -> CorpusScopeRequest<'a> {
        CorpusScopeRequest {
            tool_name: "d2save_equipped_invariant",
            fixture: None,
            fixture_flag: "--fixture",
            corpus_dir: None,
            default_corpus_dir: "tests/fixtures/savegames",
            allow_full_corpus: false,
            json_mode: false,
            is_tty: false,
        }
    }

    #[test]
    fn explicit_fixture_or_corpus_dir_proceeds_without_prompt() {
        let mut with_fixture = base_req();
        with_fixture.fixture = Some("save.d2s");
        assert_eq!(
            evaluate_corpus_scope(&with_fixture),
            ScopeDecision::Proceed { notice: None }
        );

        let mut with_corpus = base_req();
        with_corpus.corpus_dir = Some("tests/fixtures/savegames/original");
        assert_eq!(
            evaluate_corpus_scope(&with_corpus),
            ScopeDecision::Proceed { notice: None }
        );
    }

    #[test]
    fn allow_full_corpus_proceeds_with_english_notice() {
        let mut req = base_req();
        req.allow_full_corpus = true;
        match evaluate_corpus_scope(&req) {
            ScopeDecision::Proceed { notice: Some(msg) } => {
                assert!(msg.contains("full-corpus mode"));
                assert!(msg.contains("--fixture <PATH>"));
            }
            other => panic!("expected Proceed with notice, got {other:?}"),
        }
    }

    #[test]
    fn non_tty_or_json_without_scope_rejects_with_self_healing_hint() {
        let mut req = base_req();
        req.json_mode = true;
        req.is_tty = true;
        match evaluate_corpus_scope(&req) {
            ScopeDecision::Reject {
                exit_code,
                json_body,
                stderr_text,
            } => {
                assert_eq!(exit_code, 64);
                assert!(json_body.contains("missing_target_scope"));
                assert!(json_body.contains("--fixture <PATH>"));
                assert!(json_body.contains("--full-corpus"));
                assert!(stderr_text.contains("Error (d2save_equipped_invariant)"));
            }
            other => panic!("expected Reject, got {other:?}"),
        }
    }

    #[test]
    fn interactive_tty_prompts_in_english() {
        let mut req = base_req();
        req.is_tty = true;
        match evaluate_corpus_scope(&req) {
            ScopeDecision::PromptInteractive { prompt } => {
                assert!(prompt.contains("[y/N]"));
                assert!(prompt.contains("--fixture <PATH>"));
            }
            other => panic!("expected PromptInteractive, got {other:?}"),
        }
    }

    #[test]
    fn confirmation_parser_accepts_only_yes_variants() {
        assert!(parse_confirmation_answer("y\n"));
        assert!(parse_confirmation_answer("YES\r\n"));
        assert!(!parse_confirmation_answer(""));
        assert!(!parse_confirmation_answer("n"));
        assert!(!parse_confirmation_answer("no"));
    }
}

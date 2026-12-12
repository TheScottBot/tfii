//! Independent probes of the commit message check (T15), written by the test
//! agent from the house rules rather than from the implementation: a
//! Conventional Commits title with a required scope, a blank line and a body,
//! no attribution line, a title of at most 72 characters, and git's own titles
//! spared the format rules.
//!
//! The pure function is probed directly. The command is probed as a built
//! binary, over message files and over commits recorded in a throwaway git
//! repository under the system temporary directory, because the pre-push hook
//! and continuous integration read recorded commits, which git has already
//! cleaned up, while the commit-msg hook reads a message git has not.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use tfii_repository_checks::commit_message::{
    ATTRIBUTION_RULE, AUTOSQUASH_RULE, BODY_RULE, BODY_SEPARATION_RULE, COMMIT_TYPES,
    MessageSource, SCOPE_RULE, SUMMARY_RULE, TITLE_CHARACTER_LIMIT, TITLE_FORMAT_RULE,
    TITLE_LENGTH_RULE, TYPE_RULE, check_message, check_message_from,
};

const CHECKS_BINARY: &str = env!("CARGO_BIN_EXE_tfii-repository-checks");
const BODY: &str = "Changes the thing.\nSays why in a second line.\n";
/// The scissors line exactly as `git commit --verbose` writes it: a comment
/// of `>8` between two runs of 24 hyphens, built here so the typography
/// check does not read the runs as mangled dashes.
fn git_scissors_line() -> String {
    let hyphens = "-".repeat(24);
    format!("# {hyphens} >8 {hyphens}")
}

fn rules_broken(message: &str) -> Vec<&'static str> {
    check_message("probe", message)
        .into_iter()
        .map(|violation| violation.rule)
        .collect()
}

fn with_body(title: &str) -> String {
    format!("{title}\n\n{BODY}")
}

fn with_body_line(body_line: &str) -> String {
    format!("feat(search): rank parents lowest\n\nChanges the ranking.\n{body_line}\n")
}

fn assert_accepted(message: &str) {
    assert_eq!(
        rules_broken(message),
        Vec::<&str>::new(),
        "message:\n{message}"
    );
}

fn assert_refused(message: &str) {
    assert!(
        !rules_broken(message).is_empty(),
        "a message that breaks the rules was accepted:\n{message}"
    );
}

fn assert_refused_for(message: &str, expected_rule: &str) {
    assert!(
        rules_broken(message).contains(&expected_rule),
        "expected {expected_rule}, got {:?} for message:\n{message}",
        rules_broken(message)
    );
}

mod title_probes {
    use super::*;

    #[test]
    fn every_type_is_accepted_and_nothing_else() {
        for commit_type in [
            "feat", "fix", "docs", "test", "build", "ci", "chore", "refactor",
        ] {
            assert!(COMMIT_TYPES.contains(&commit_type));
            assert_accepted(&with_body(&format!("{commit_type}(tree): change it")));
        }
        assert_eq!(COMMIT_TYPES.len(), 8);
        for wrong_type in [
            "perf", "style", "revert", "feature", "FEAT", "Fix", "Docs", "CI", "chores", "",
        ] {
            assert_refused_for(
                &with_body(&format!("{wrong_type}(tree): change it")),
                TYPE_RULE,
            );
        }
    }

    #[test]
    fn the_scope_is_required_and_kept_to_its_characters() {
        assert_refused_for(&with_body("feat: rank"), SCOPE_RULE);
        assert_refused_for(&with_body("feat(): rank"), SCOPE_RULE);
        for scope in [
            "Search", "a b", " search", "a/b", "a.b", "a_b", "9a", "-a", "a(b)",
        ] {
            assert!(
                !rules_broken(&with_body(&format!("feat({scope}): rank"))).is_empty(),
                "scope {scope} was accepted"
            );
        }
        for scope in ["search", "we2", "tfii-panel", "a"] {
            assert_accepted(&with_body(&format!("feat({scope}): rank")));
        }
    }

    #[test]
    fn nested_or_unbalanced_parentheses_are_refused() {
        for title in [
            "feat(a(b)): rank",
            "feat((a)): rank",
            "feat(a: rank",
            "feat a): rank",
        ] {
            assert!(
                !rules_broken(&with_body(title)).is_empty(),
                "title {title} was accepted"
            );
        }
    }

    #[test]
    fn the_breaking_marker_belongs_after_the_scope_only() {
        assert_accepted(&with_body("feat(protocol)!: drop the first version"));
        assert_refused(&with_body("feat!(protocol): drop it"));
        assert_refused(&with_body("feat(protocol)!!: drop it"));
        assert_refused(&with_body("feat(protocol) !: drop it"));
    }

    #[test]
    fn exactly_one_space_follows_the_colon() {
        assert_refused_for(&with_body("feat(search):rank"), SUMMARY_RULE);
        assert_refused_for(&with_body("feat(search):  rank"), SUMMARY_RULE);
        assert_refused_for(&with_body("feat(search):\trank"), SUMMARY_RULE);
        assert_refused_for(&with_body("feat(search):\u{a0}rank"), SUMMARY_RULE);
        assert_refused_for(&with_body("feat(search): \u{a0}rank"), SUMMARY_RULE);
        assert_refused(&with_body("feat(search) : rank"));
        assert_refused_for(&with_body(" feat(search): rank"), TYPE_RULE);
    }

    #[test]
    fn the_limit_is_seventy_two_characters_in_any_script() {
        let opening = "feat(search): ";
        let filler_count = TITLE_CHARACTER_LIMIT - opening.chars().count();
        for filler in ["a", "\u{e9}", "\u{65e5}", "\u{1F600}"] {
            let at_limit = format!("{opening}{}", filler.repeat(filler_count));
            assert_eq!(at_limit.chars().count(), 72);
            assert_accepted(&with_body(&at_limit));
            assert_refused_for(
                &with_body(&format!("{at_limit}{filler}")),
                TITLE_LENGTH_RULE,
            );
        }
        assert_eq!(TITLE_CHARACTER_LIMIT, 72);
    }

    #[test]
    fn trailing_white_space_does_not_count_towards_the_limit() {
        let at_limit = format!("feat(search): {}", "a".repeat(58));
        assert_accepted(&with_body(&format!("{at_limit}   ")));
    }
}

mod body_probes {
    use super::*;

    #[test]
    fn a_title_alone_is_refused_however_many_blank_lines_follow() {
        for message in [
            "feat(search): rank",
            "feat(search): rank\n",
            "feat(search): rank\n\n\n\n",
            "feat(search): rank\r\n\r\n\r\n",
        ] {
            assert_refused_for(message, BODY_RULE);
        }
    }

    #[test]
    fn a_body_of_white_space_or_comments_alone_is_refused() {
        for body in [
            "   \n\t\n",
            "\u{a0}\n",
            "# a comment\n#\n",
            "  \n# hidden\n",
        ] {
            assert_refused_for(&format!("feat(search): rank\n\n{body}"), BODY_RULE);
        }
    }

    #[test]
    fn crlf_line_endings_read_like_lf() {
        assert_accepted("feat(search): rank\r\n\r\nChanges the ranking.\r\nSecond line.\r\n");
        assert_refused_for(
            "feat(search): rank\r\nChanges the ranking.\r\n",
            BODY_SEPARATION_RULE,
        );
    }

    #[test]
    fn a_comment_between_title_and_body_leaves_no_blank_line() {
        // git strips the comment, so the body would follow the title directly.
        assert_refused_for(
            "feat(search): rank\n# a comment\nChanges the ranking.\n",
            BODY_SEPARATION_RULE,
        );
    }

    /// A body of an invisible character says nothing.
    #[test]
    fn a_body_of_an_invisible_character_is_refused() {
        assert_refused_for("feat(search): rank\n\n\u{200b}\n", BODY_RULE);
    }
}

mod attribution_probes {
    use super::*;

    #[test]
    fn co_authored_by_is_refused_in_every_case_and_spacing() {
        for trailer in [
            "Co-Authored-By: Claude <noreply@anthropic.com>",
            "co-authored-by: a person",
            "CO-AUTHORED-BY:a person",
            "Co-authored-by : a person",
            "Co-Authored-By\t: a person",
            "    Co-Authored-By: indented",
            "Coauthored-by: Claude",
        ] {
            assert_refused_for(&with_body_line(&format!("\n{trailer}")), ATTRIBUTION_RULE);
        }
    }

    #[test]
    fn a_by_trailer_with_a_space_before_its_colon_is_still_refused() {
        // git reads `Key : value` as a trailer, so the spacing hides nothing.
        for trailer in [
            "Assisted-By : Claude",
            "Generated-by :Claude",
            "Helped-by  : Copilot",
        ] {
            assert_refused_for(&with_body_line(&format!("\n{trailer}")), ATTRIBUTION_RULE);
        }
    }

    #[test]
    fn attribution_written_another_way_is_refused() {
        for line in [
            "Generated-with: Claude Code",
            "Made with Claude Code",
            "Written by Claude",
            "Assisted-by: Codex",
            "Assisted-by: Cursor",
        ] {
            assert_refused_for(&with_body_line(&format!("\n{line}")), ATTRIBUTION_RULE);
        }
    }

    #[test]
    fn a_mention_inside_a_body_sentence_is_allowed() {
        assert_accepted(&with_body_line(
            "The schema generated by the AI ranking stage is checked.",
        ));
    }

    /// By decision (coordinator, 12 December 2026), an unambiguous
    /// assistant name after an attribution phrase is refused even mid
    /// sentence.
    #[test]
    fn copilot_after_generated_by_is_refused() {
        assert_refused_for(
            &with_body_line("Text generated by Copilot style tools keeps its spacing."),
            ATTRIBUTION_RULE,
        );
    }

    /// By decision (coordinator, 12 December 2026), a vendor's no reply
    /// address is refused anywhere, even inside a sentence.
    #[test]
    fn a_vendor_no_reply_address_is_refused_even_inside_a_sentence() {
        assert_refused_for(
            &with_body_line("Mail to noreply@anthropic.com is now refused by the parser."),
            ATTRIBUTION_RULE,
        );
    }

    #[test]
    fn a_mention_in_the_title_or_body_is_allowed() {
        assert_accepted(&with_body("feat(hooks): refuse co-authored-by trailers"));
        assert_accepted(&with_body_line(
            "This mentions Claude and Anthropic by name.",
        ));
        assert_accepted(&with_body_line(
            "Signed-off-by: A Person <person@example.com>",
        ));
    }

    #[test]
    fn a_short_run_of_hyphens_is_not_the_scissors_line() {
        // git cuts only at its exact scissors line, so anything else is kept
        // in the commit and the trailer below it reaches the history.
        let two_hyphens = "-".repeat(2);
        for fake_scissors in [
            format!("# {two_hyphens} >8 {two_hyphens}"),
            "#- >8 -".to_owned(),
            "# - >8 -".to_owned(),
        ] {
            let message = format!(
                "fix(search): keep order\n\nKeeps the order.\n{fake_scissors}\n\
                 Co-Authored-By: Claude <noreply@anthropic.com>\n"
            );
            assert_refused_for(&message, ATTRIBUTION_RULE);
        }
    }

    #[test]
    fn the_real_scissors_line_still_hides_the_verbose_diff() {
        let scissors_line = git_scissors_line();
        let message = format!(
            "fix(search): keep order\n\nKeeps the order.\n{scissors_line}\n\
             diff --git a/x b/x\n+Co-Authored-By: in the diff\n"
        );
        assert_accepted(&message);
    }

    /// Look alike hyphens make a line GitHub ignores, but the line still
    /// credits an assistant.
    #[test]
    fn co_authored_by_with_look_alike_hyphens_is_refused() {
        assert_refused_for(
            &with_body_line("\nCo\u{2010}Authored\u{2010}By: Claude"),
            ATTRIBUTION_RULE,
        );
    }
}

mod git_title_probes {
    use super::*;

    #[test]
    fn titles_git_really_writes_are_spared() {
        for message in [
            "Merge branch 'feature'\n",
            "Merge branch 'main' of github.com:example/tfii\n",
            "Merge remote-tracking branch 'origin/main'\n",
            "Merge tag 'v1'\n",
            "Merge commit '1a2b3c4'\n",
            "Revert \"feat(search): rank\"\n\nThis reverts commit 1a2b3c4.\n",
            "fixup! feat(search): rank\n",
            "squash! feat(search): rank\n",
            "amend! feat(search): rank\n",
        ] {
            assert_accepted(message);
        }
    }

    #[test]
    fn a_revert_of_a_revert_is_spared() {
        // git 2.43 and later title the revert of a revert `Reapply "..."`.
        assert_accepted("Reapply \"feat(search): rank\"\n\nThis reverts commit 1a2b3c4.\n");
    }

    #[test]
    fn a_title_merely_starting_with_merge_is_not_spared() {
        for message in [
            "Merge whatever I like\n",
            "Merge stuff into the search crate\n",
            "Revert \"anything at all\n",
        ] {
            assert!(
                !rules_broken(message).is_empty(),
                "a hand written title skipped the rules:\n{message}"
            );
        }
    }
}

/// Probes of the reworked surface (retest): recorded and draft sources,
/// the exact title grammar, and the names list against ordinary English.
mod rework_probes {
    use super::*;

    fn recorded_rules_broken(message: &str) -> Vec<&'static str> {
        check_message_from("probe", message, MessageSource::Recorded)
            .into_iter()
            .map(|violation| violation.rule)
            .collect()
    }

    #[test]
    fn autosquash_titles_pass_as_drafts_and_are_refused_once_recorded() {
        for message in [
            "fixup! feat(search): rank\n",
            "squash! feat(search): rank\n",
            "amend! feat(search): rank\n\nA new body.\n",
        ] {
            assert_accepted(message);
            assert_eq!(recorded_rules_broken(message), vec![AUTOSQUASH_RULE]);
        }
    }

    #[test]
    fn a_recorded_message_keeps_its_comment_and_scissors_lines() {
        let scissors_line = git_scissors_line();
        let hidden =
            format!("feat(search): rank\n\nRanks.\n{scissors_line}\nCo-Authored-By: Claude\n");
        assert_accepted(&hidden);
        assert!(recorded_rules_broken(&hidden).contains(&ATTRIBUTION_RULE));
        assert!(
            recorded_rules_broken("feat(search): rank\n\n# Co-Authored-By: Claude\n")
                .contains(&ATTRIBUTION_RULE)
        );
    }

    #[test]
    fn a_draft_honours_a_configured_comment_prefix() {
        let source = MessageSource::Draft {
            comment_prefix: ";",
        };
        let message = "feat(search): rank\n\n# kept as body text\n; Co-Authored-By: Claude\n";
        assert_eq!(check_message_from("probe", message, source), Vec::new());
        let scissors = format!("; {0} >8 {0}", "-".repeat(24));
        let below = format!("feat(search): rank\n\nRanks.\n{scissors}\nCo-Authored-By: x\n");
        assert_eq!(check_message_from("probe", &below, source), Vec::new());
    }

    #[test]
    fn every_merge_title_git_writes_is_spared() {
        for title in [
            "Merge branch 'feature'",
            "Merge branch 'feature' into main",
            "Merge branch 'main' of github.com:example/tfii",
            "Merge branch 'main' of https://example.com/tfii into main",
            "Merge branches 'a', 'b' and 'c'",
            "Merge remote-tracking branch 'origin/main'",
            "Merge tag 'v1'",
            "Merge commit '1a2b3c4'",
            "Merge pull request #12 from example/branch",
            "Revert \"feat(search): rank\"",
            "Reapply \"feat(search): rank\"",
            "Revert \"Revert \"feat(search): rank\"\"",
        ] {
            assert_accepted(&format!("{title}\n"));
            assert_eq!(
                recorded_rules_broken(&format!("{title}\n")),
                Vec::<&str>::new()
            );
        }
    }

    #[test]
    fn near_misses_of_the_merge_grammar_are_not_spared() {
        for title in [
            "Merge whatever I like",
            "Merge branch feature",
            "Merge branch ''",
            "Merge branch 'x' and more words",
            "Merge branch 'x' into main please",
            "Merge tag 'v1' of ",
            "Merge pull request #x from a/b",
            "Merge pull request #12 from two words",
            "Revert \"\"",
            "Revert \"unclosed",
            "Reapply something",
        ] {
            assert_refused(&format!("{title}\n"));
        }
    }

    #[test]
    fn ordinary_words_in_sentences_are_not_attribution() {
        for sentence in [
            "The AI ranking stage is checked.",
            "Ai is spelt this way in the lexer test.",
            "Moves the cursor to the end of the field.",
            "Cursor: the text cursor is drawn wider.",
            "Note: the opus of tests keeps growing.",
            "Haiku: a short test name.",
            "Made with care; the cursor now wraps.",
            "Generated by the schema generator.",
        ] {
            assert_accepted(&with_body_line(sentence));
        }
    }

    #[test]
    fn cursor_as_a_programming_term_after_built_with_is_not_attribution() {
        assert_accepted(&with_body_line(
            "Built with cursor handling for the search box.",
        ));
        assert_accepted(&with_body_line("Tested-with: cursor keys on macOS"));
    }

    #[test]
    fn a_trailer_naming_a_person_who_shares_an_assistant_name_is_allowed() {
        for trailer in [
            "Signed-off-by: Claude Dupont <claude@example.com>",
            "Reviewed-by: Devin Smith <devin@example.com>",
            "Reported-by: Bard Larsen <bard@example.com>",
        ] {
            assert_accepted(&with_body_line(&format!("\n{trailer}")));
        }
    }

    /// Final round: an attribution trailer naming an assistant in lower
    /// case, where no person's name is meant, and prose naming an LLM.
    #[test]
    fn a_lower_case_assistant_name_or_an_llm_in_attribution_is_refused() {
        for line in [
            "Assisted-by: claude",
            "Co-developed-with: claude",
            "assisted-by: sonnet 4",
            "Generated by an LLM",
            "Written by an LLM",
        ] {
            assert_refused_for(&with_body_line(&format!("\n{line}")), ATTRIBUTION_RULE);
        }
    }

    #[test]
    fn plain_attribution_without_a_colon_or_with_a_filler_word_is_refused() {
        for line in [
            "Co-Authored-By Claude",
            "Generated by an AI assistant",
            "Generated with help from Claude",
        ] {
            assert_refused_for(&with_body_line(&format!("\n{line}")), ATTRIBUTION_RULE);
        }
    }
}

mod command_probes {
    use super::*;

    static NEXT_DIRECTORY_NUMBER: AtomicUsize = AtomicUsize::new(0);

    /// A fresh directory under the system temporary directory, removed when
    /// dropped.
    struct ScratchDirectory {
        path: PathBuf,
    }

    impl ScratchDirectory {
        fn new(purpose: &str) -> Self {
            let directory_number = NEXT_DIRECTORY_NUMBER.fetch_add(1, Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!(
                "tfii-commit-message-independent-{}-{purpose}-{directory_number}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("scratch directory");
            Self { path }
        }
    }

    impl Drop for ScratchDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn run_checks(working_directory: &Path, arguments: &[&str]) -> Output {
        Command::new(CHECKS_BINARY)
            .args(arguments)
            .current_dir(working_directory)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .expect("the checks binary runs")
    }

    fn run_git(repository: &Path, arguments: &[&str]) {
        let git_result = Command::new("git")
            .args([
                "-c",
                "user.name=Probe",
                "-c",
                "user.email=probe@example.com",
            ])
            .args([
                "-c",
                "core.hooksPath=/dev/null",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(arguments)
            .current_dir(repository)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .expect("git runs");
        assert!(
            git_result.status.success(),
            "git {arguments:?} failed: {}",
            String::from_utf8_lossy(&git_result.stderr)
        );
    }

    /// A repository whose commits hold the given messages, recorded with
    /// `--cleanup=whitespace`, the cleanup git applies to `git commit -m` and
    /// `git commit -F` when no editor opens.
    fn repository_with_messages(purpose: &str, messages: &[&str]) -> ScratchDirectory {
        let scratch = ScratchDirectory::new(purpose);
        run_git(&scratch.path, &["init", "--quiet", "--initial-branch=main"]);
        for message in messages {
            let message_path = scratch.path.join(".probe-message");
            std::fs::write(&message_path, message).expect("message file");
            run_git(
                &scratch.path,
                &[
                    "commit",
                    "--quiet",
                    "--allow-empty",
                    "--cleanup=whitespace",
                    "--file",
                    ".probe-message",
                ],
            );
        }
        scratch
    }

    fn check_message_file(message: &str) -> Output {
        let scratch = ScratchDirectory::new("file");
        let message_path = scratch.path.join("COMMIT_EDITMSG");
        std::fs::write(&message_path, message).expect("message file");
        run_checks(
            &scratch.path,
            &[
                "commit-message",
                "--file",
                message_path.to_str().expect("UTF-8 path"),
            ],
        )
    }

    #[test]
    fn a_good_message_file_exits_zero_and_a_bad_one_exits_one() {
        let good = check_message_file(&with_body("feat(search): rank"));
        assert_eq!(good.status.code(), Some(0));
        let bad = check_message_file("Update things\n");
        assert_eq!(bad.status.code(), Some(1));
        let report = String::from_utf8_lossy(&bad.stdout);
        assert!(report.contains(TITLE_FORMAT_RULE), "report: {report}");
        assert!(report.contains("1 violation") || report.contains("2 violation"));
    }

    #[test]
    fn a_missing_file_or_bad_usage_exits_two_with_a_reason() {
        let scratch = ScratchDirectory::new("usage");
        let missing = run_checks(&scratch.path, &["commit-message", "--file", "absent-file"]);
        assert_eq!(missing.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&missing.stderr).contains("absent-file"));
        for arguments in [
            &["commit-message"][..],
            &["commit-message", "--file"][..],
            &["commit-message", "--revisions"][..],
            &["commit-message", "--bogus", "x"][..],
        ] {
            let usage = run_checks(&scratch.path, arguments);
            assert_eq!(usage.status.code(), Some(2), "arguments {arguments:?}");
            assert!(String::from_utf8_lossy(&usage.stderr).contains("usage"));
        }
    }

    #[test]
    fn an_unknown_revision_exits_two_not_zero() {
        let repository = repository_with_messages("unknown", &[&with_body("feat(search): rank")]);
        let outcome = run_checks(
            &repository.path,
            &["commit-message", "--revisions", "no-such-revision"],
        );
        assert_eq!(outcome.status.code(), Some(2));
    }

    #[test]
    fn one_bad_commit_in_a_range_fails_the_range_and_is_named() {
        let repository = repository_with_messages(
            "range",
            &[
                &with_body("chore(tree): start"),
                &with_body("feat(search): good before"),
                "Bad middle message\n",
                &with_body("fix(search): good after"),
            ],
        );
        let outcome = run_checks(
            &repository.path,
            &["commit-message", "--revisions", "HEAD~3..HEAD"],
        );
        assert_eq!(outcome.status.code(), Some(1));
        let report = String::from_utf8_lossy(&outcome.stdout);
        assert!(report.contains("3 message(s)"), "report: {report}");
        assert_eq!(
            report.matches(TITLE_FORMAT_RULE).count(),
            1,
            "report: {report}"
        );
        let clean = run_checks(
            &repository.path,
            &["commit-message", "--revisions", "HEAD~1..HEAD"],
        );
        assert_eq!(clean.status.code(), Some(0));
    }

    #[test]
    fn an_empty_range_passes_and_says_it_checked_nothing() {
        let repository = repository_with_messages("empty", &[&with_body("feat(search): rank")]);
        let outcome = run_checks(
            &repository.path,
            &["commit-message", "--revisions", "HEAD..HEAD"],
        );
        assert_eq!(outcome.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&outcome.stdout).contains("0 message(s)"));
    }

    #[test]
    fn a_recorded_trailer_below_a_scissors_line_is_refused() {
        // `git commit -m` and `git commit -F` keep the scissors line and all
        // that follows it, so the recorded commit carries the trailer and the
        // pre-push hook and continuous integration must see it.
        let scissors_line = git_scissors_line();
        let hidden = format!(
            "test(hooks): hide a trailer\n\nAdds a file.\n\n{scissors_line}\n\
             Co-Authored-By: Claude <noreply@anthropic.com>\n"
        );
        let repository = repository_with_messages("scissors", &[&hidden]);
        let outcome = run_checks(&repository.path, &["commit-message", "--revisions", "HEAD"]);
        assert_eq!(
            outcome.status.code(),
            Some(1),
            "report: {}",
            String::from_utf8_lossy(&outcome.stdout)
        );
    }

    #[test]
    fn a_recorded_comment_line_trailer_is_refused() {
        let hidden = "test(hooks): hide a trailer\n\nAdds a file.\n\n\
                      # Co-Authored-By: Claude <noreply@anthropic.com>\n";
        let repository = repository_with_messages("comment", &[hidden]);
        let outcome = run_checks(&repository.path, &["commit-message", "--revisions", "HEAD"]);
        assert_eq!(outcome.status.code(), Some(1));
    }

    #[test]
    fn a_recorded_fixup_commit_is_refused_by_the_command() {
        let repository = repository_with_messages(
            "fixup",
            &[
                &with_body("feat(search): rank"),
                "fixup! feat(search): rank\n",
            ],
        );
        let outcome = run_checks(
            &repository.path,
            &["commit-message", "--revisions", "HEAD~1..HEAD"],
        );
        assert_eq!(outcome.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&outcome.stdout).contains(AUTOSQUASH_RULE));
    }

    #[test]
    fn a_message_file_honours_the_repository_comment_character() {
        let repository =
            repository_with_messages("comment-char", &[&with_body("feat(search): rank")]);
        run_git(&repository.path, &["config", "core.commentChar", ";"]);
        let message_path = repository.path.join("COMMIT_EDITMSG");
        std::fs::write(
            &message_path,
            "feat(search): rank\n\nRanks parents lowest.\n; Co-Authored-By: Claude\n",
        )
        .expect("message file");
        let outcome = run_checks(
            &repository.path,
            &[
                "commit-message",
                "--file",
                message_path.to_str().expect("UTF-8 path"),
            ],
        );
        assert_eq!(
            outcome.status.code(),
            Some(0),
            "report: {}",
            String::from_utf8_lossy(&outcome.stdout)
        );
    }
}

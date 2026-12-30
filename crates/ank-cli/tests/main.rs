//! The one integration test target of `ank-cli`: every file beside this one is
//! a module of it, so the dependency tree is linked once rather than once per
//! file (TASK-22af5b0918a4). `Cargo.toml` sets `autotests = false` and names
//! this file, so a new suite is a new `mod` line here and never a new binary.
//!
//! The helpers are declared here, once, and each suite reaches them as
//! `crate::scratch`, `crate::fixture` and `crate::index_file`.

mod fixture;
mod index_file;
mod legacy_anchor;
mod scratch;

mod accept_rescope;
mod accept_tag;
mod adopt;
mod adr_amends;
mod adr_enforced_by;
mod amend_amends;
mod amends_context;
mod amends_cost;
mod amends_json;
mod answer_rows;
mod archive_checkout;
mod archive_digest;
mod attest_ids;
mod check_fold;
mod check_owed;
mod claim_branch;
mod claims_refspec;
mod claims_remote;
mod cli;
mod context_since;
mod corpora_schema;
mod dead_scope_awaited;
mod dead_scope_ratified;
mod doc_replay;
mod done_lock;
mod done_out_of_scope;
mod done_output;
mod done_stdin_pipe;
mod git_cache;
mod guard_config;
mod guide;
mod help_new;
mod hooks_guard;
mod hooks_install;
mod hooks_run;
mod hooks_status;
mod hot_rows;
mod index_per_schema;
mod init_at;
mod init_bootstrap;
mod init_origin;
mod init_refspec;
mod init_requires_ank;
mod init_wal_ignore;
mod install_provenance;
mod log_rewritten;
mod mcp;
mod new_scope_hint;
mod peer_aggregate;
mod peer_blocked_by;
mod peer_check_required;
mod peer_claimable;
mod peer_default_branch;
mod peer_execution;
mod peer_half_declared;
mod peer_ids;
mod peer_override;
mod peer_scope;
mod peer_scope_reverse;
mod peer_url_refusal;
mod peer_worktree;
mod proof_superseded;
mod prose;
mod push_refused_before_update;
mod ratify_ref;
mod recall;
mod recall_links;
mod recall_scoped_logs;
mod ref_record_compat;
mod refs_direct;
mod refusal_json;
mod reject;
mod release_counts;
mod release_rows;
mod remote_without_claim;
mod renewal_noop;
mod requires_ank;
mod schema;
mod schema_ahead_index;
mod signature_cache;
mod signers;
mod skill;
mod spec_page;
mod stale_lease_release;
mod status;
mod update;
mod verifier_env;
mod verifier_reuse;
mod verifiers_per_crate;
mod verify_verb;
mod warm_readers;
mod watch;
mod watch_declare;
mod watch_remote;
mod writes;

/// GitHub #873: an argument that is not valid Unicode is refused with a
/// documented exit code and one line on stderr, never a panic and exit 101.
/// Unix builds the argument from the byte 0xff; Windows, whose arguments are
/// UTF-16, from the unpaired surrogate 0xD800, the one value there that is no
/// Unicode either. Both reach the same refusal, and each platform runs its own.
mod non_unicode_argument {
    use std::ffi::OsString;
    use std::process::{Command, Output};

    const ANK: &str = env!("CARGO_BIN_EXE_ank");

    #[cfg(unix)]
    fn not_unicode() -> OsString {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(vec![b'a', 0xff, b'b'])
    }

    #[cfg(windows)]
    fn not_unicode() -> OsString {
        use std::os::windows::ffi::OsStringExt;
        OsString::from_wide(&[u16::from(b'a'), 0xD800, u16::from(b'b')])
    }

    fn run(args: &[OsString]) -> Output {
        let mut cmd = Command::new(ANK);
        cmd.args(args).current_dir(std::env::temp_dir());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("ANK_GUARD") {
                cmd.env_remove(key);
            }
        }
        cmd.output().expect("the binary runs")
    }

    fn assert_refused(out: &Output) -> String {
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(1), "stderr: {stderr}");
        assert!(!stderr.contains("panicked"), "a panic: {stderr}");
        assert_eq!(stderr.lines().count(), 1, "one line: {stderr:?}");
        assert!(out.stdout.is_empty(), "stdout: {:?}", out.stdout);
        stderr
    }

    #[test]
    fn a_verb_given_an_argument_that_is_not_unicode_refuses_it_in_one_line() {
        for args in [
            vec![OsString::from("context"), not_unicode()],
            vec![OsString::from("find"), not_unicode()],
            vec![not_unicode()],
        ] {
            let stderr = assert_refused(&run(&args));
            assert!(
                stderr.starts_with("error[1]: ") && stderr.contains("not valid Unicode"),
                "the refusal names the defect: {stderr}"
            );
        }
    }

    #[test]
    fn under_json_the_refusal_is_the_one_document_on_stderr() {
        let out = run(&[
            OsString::from("find"),
            OsString::from("--json"),
            not_unicode(),
        ]);
        let stderr = assert_refused(&out);
        assert!(
            stderr.starts_with("{\"contract\":")
                && stderr.contains("\"error\":{\"code\":1,\"name\":\"Generic\",")
                && stderr.contains("not valid Unicode"),
            "one refusal document: {stderr}"
        );
    }
}

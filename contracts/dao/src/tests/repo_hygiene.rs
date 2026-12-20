//! Repository hygiene checks that read files from the checkout rather than
//! exercising the contract: the ADR index (#443), dead code that must stay
//! deleted (#446, #448), and the integration workflow's script references
//! (#444).

extern crate std;

use std::fs;
use std::string::String;
use std::vec::Vec;

const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn read(rel: &str) -> String {
    let path = std::format!("{REPO_ROOT}/{rel}");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path} must be readable: {e}"))
}

fn exists(rel: &str) -> bool {
    std::path::Path::new(&std::format!("{REPO_ROOT}/{rel}")).exists()
}

/// `0001` .. `NNNN` numbers of the ADR files present in `docs/adr/`.
fn adr_numbers_on_disk() -> Vec<u32> {
    let mut nums: Vec<u32> = fs::read_dir(std::format!("{REPO_ROOT}/docs/adr"))
        .expect("docs/adr must be readable")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            let (prefix, _) = name.split_once('-')?;
            (prefix.len() == 4).then(|| prefix.parse().ok()).flatten()
        })
        .collect();
    nums.sort_unstable();
    nums
}

/// The first cell of every table row in the ADR README that names an ADR
/// number, whether as a link (`[0004](...)`) or a bare number (`0002`).
fn adr_numbers_in_readme_tables(readme: &str) -> Vec<u32> {
    readme
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('|'))
        .filter_map(|l| {
            let cell = l.trim_matches('|').split('|').next()?.trim();
            let digits = cell.trim_start_matches('[');
            digits.get(..4)?.parse().ok()
        })
        .collect()
}

// ==================== issue #443: ADR numbering gaps ====================
#[test]
fn adr_readme_accounts_for_every_number_up_to_the_highest() {
    let on_disk = adr_numbers_on_disk();
    let max = *on_disk.last().expect("at least one ADR exists");
    let readme = read("docs/adr/README.md");
    let listed = adr_numbers_in_readme_tables(&readme);

    for n in 1..=max {
        assert!(
            listed.contains(&n),
            "ADR {n:04} is neither in the index nor in the unused-numbers table of docs/adr/README.md"
        );
    }
    for n in &on_disk {
        assert!(
            readme.contains(&std::format!("[{n:04}](./{n:04}-")),
            "ADR {n:04} exists on disk but is not linked from the index"
        );
    }
}

#[test]
fn adr_readme_documents_append_only_numbering() {
    let readme = read("docs/adr/README.md");
    assert!(readme.contains("append-only"));
    assert!(readme.contains("Never reuse a skipped number"));
    assert!(readme.contains("Never renumber"));
}

// ==================== issue #446: orphaned repay_partial ====================
#[test]
fn orphaned_repay_partial_helper_stays_deleted() {
    let loans = read("contracts/dao/src/loans.rs");
    assert!(!loans.contains("fn repay_partial("));
    assert!(!loans.contains("\"loan_partial_repaid\""));
    assert!(!loans.contains("allow(dead_code"));
}

// ==================== issue #448: dead TotalContributions key ====================
#[test]
fn dead_total_contributions_key_stays_deleted() {
    let storage = read("contracts/dao/src/storage.rs");
    assert!(!storage.contains("TotalContributions"));
    assert!(!storage.contains("fn get_total_contributions"));
    assert!(!storage.contains("fn set_total_contributions"));
    assert!(!storage.contains("allow(dead_code"));
}

// ==================== issue #444: integration workflow scripts ====================
/// Workflow triggers live in the top-level `on:` block, up to the next
/// unindented key.
fn workflow_triggers(workflow: &str) -> String {
    let mut out = String::new();
    let mut in_on = false;
    for line in workflow.lines() {
        if line.starts_with("on:") {
            in_on = true;
            continue;
        }
        if in_on {
            if !line.is_empty() && !line.starts_with(' ') && !line.starts_with('#') {
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn integration_workflow_only_runs_automatically_when_its_scripts_exist() {
    let workflow = read(".github/workflows/integration.yml");
    let triggers = workflow_triggers(&workflow);
    let runs_automatically = triggers.contains("push:") || triggers.contains("pull_request:");

    let missing: Vec<&str> = workflow
        .split("./scripts/")
        .skip(1)
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|script| !exists(&std::format!("scripts/{script}")))
        .collect();

    assert!(
        !runs_automatically || missing.is_empty(),
        "integration.yml runs on push/PR but calls missing scripts: {missing:?}"
    );
    if !missing.is_empty() {
        let readme = read("README.md");
        assert!(
            workflow.contains("DISABLED (#444)") && readme.contains("#444"),
            "a disabled integration workflow must say why in both the workflow and README.md"
        );
    }
}

// ==================== issues #435, #436: reserved ADRs written ====================
#[test]
fn reserved_adrs_0006_and_0007_are_written_and_indexed() {
    let readme = read("docs/adr/README.md");
    for (num, slug, title, topics) in [
        (
            "0006",
            "stake-collateral",
            "Stake-as-collateral loans",
            [
                "voting_weight",
                "treasury_balance_in_asset",
                "default_penalty_bps",
                "ADR-0008",
            ],
        ),
        (
            "0007",
            "fee-governance",
            "Membership fee governance via timelock",
            [
                "propose_policy_update",
                "TIMELOCK_DURATION",
                "Member.contribution",
                "register_member",
            ],
        ),
    ] {
        let path = std::format!("docs/adr/{num}-{slug}.md");
        let adr = read(&path);
        assert!(adr.starts_with(&std::format!("# ADR-{num}: {title}\n")));
        assert!(adr.contains("- **Status:** Proposed"));
        for section in [
            "## Context",
            "## Decision",
            "## Alternatives considered",
            "## Consequences",
        ] {
            assert!(adr.contains(section), "{path} is missing {section}");
        }
        for topic in topics {
            assert!(adr.contains(topic), "{path} does not address {topic}");
        }
        assert!(readme.contains(&std::format!(
            "| [{num}](./{num}-{slug}.md) | {title} | Proposed |"
        )));
        assert!(!readme.contains(&std::format!("| {num} | Reserved")));
    }
}

// ==================== issue #440: stale pauser-error note ====================
#[test]
fn admin_guide_lists_the_pauser_errors_that_error_rs_defines() {
    let guide = read("docs/ADMIN_GUIDE.md");
    let errors = read("contracts/dao/src/error.rs");
    assert!(!guide.contains("not yet defined in `error.rs`"));
    assert!(!guide.contains("does not compile"));
    assert!(!guide.contains("undefined-variant"));
    for (code, name) in [(81, "AlreadyPauser"), (82, "NotPauser")] {
        assert!(errors.contains(&std::format!("    {name} = {code},")));
        assert!(guide.contains(&std::format!("| {code} | `{name}` |")));
    }
}

// ==================== issue #736: dead total_active_contributions ====================
#[test]
fn dead_total_active_contributions_helper_stays_deleted() {
    let membership = read("contracts/dao/src/membership.rs");
    assert!(!membership.contains("fn total_active_contributions"));
}

// ==================== issue #729: dependabot tracks the TS bindings ====================
#[test]
fn dependabot_tracks_the_typescript_bindings_package() {
    let config = read(".github/dependabot.yml");
    let npm_entry = config
        .split("- package-ecosystem:")
        .find(|entry| entry.trim_start().starts_with("\"npm\""))
        .expect("dependabot.yml must have an npm ecosystem entry");

    assert!(npm_entry.contains("directory: \"/bindings/ts\""));
    assert!(npm_entry.contains("interval: \"weekly\""));
    assert!(exists("bindings/ts/package.json"));
}

// ==================== issue #727: least-privilege integration workflow ====================
/// The body of one job under `jobs:`, up to the next job or top-level key.
fn workflow_job(workflow: &str, job: &str) -> String {
    let header = std::format!("  {job}:");
    let mut out = String::new();
    let mut in_job = false;
    for line in workflow.lines() {
        if line == header {
            in_job = true;
            continue;
        }
        if !in_job {
            continue;
        }
        if !line.is_empty() && !line.starts_with("   ") {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[test]
fn integration_test_job_declares_least_privilege_permissions() {
    let workflow = read(".github/workflows/integration.yml");
    let job = workflow_job(&workflow, "test");

    assert!(!job.is_empty(), "integration.yml must define a `test` job");
    assert!(job.contains("    permissions:\n      contents: read\n"));
    assert!(!job.contains(": write"));
}

// ==================== issue #726: distinct workflow cache keys ====================
fn cache_key_in_job(workflow: &str, job: &str) -> String {
    workflow_job(workflow, job)
        .lines()
        .find_map(|line| line.trim().strip_prefix("key: ").map(String::from))
        .unwrap_or_else(|| panic!("job `{job}` must define a cache key"))
}

#[test]
fn ci_check_and_integration_test_use_distinct_cache_keys() {
    let ci = read(".github/workflows/ci.yml");
    let integration = read(".github/workflows/integration.yml");

    let ci_key = cache_key_in_job(&ci, "check");
    let integration_key = cache_key_in_job(&integration, "test");

    assert_ne!(
        ci_key, integration_key,
        "ci.yml's check job and integration.yml's test job must not share a cache key"
    );
    assert!(
        workflow_job(&ci, "check").contains("integration.yml"),
        "ci.yml's check job must explain why its cache key stays distinct from integration.yml"
    );
    assert!(
        workflow_job(&integration, "test").contains("ci.yml"),
        "integration.yml's test job must explain why its cache key stays distinct from ci.yml"
    );
}

// ==================== issue #728: loan quorum denominator documented ====================
#[test]
fn loan_proposal_quorum_denominator_is_documented() {
    let loans = read("contracts/dao/src/loans.rs");
    let invariants = read("docs/INVARIANTS.md");

    assert!(
        loans.contains("intentionally including the borrower") && loans.contains("Invariant G7"),
        "loans.rs must document why loan-proposal quorum includes the borrower"
    );
    assert!(
        invariants.contains("### G7 — Loan-proposal quorum denominator includes the borrower")
            && invariants.contains("Error::BorrowerCannotVote"),
        "docs/INVARIANTS.md must document Invariant G7 for the borrower-inclusive quorum denominator"
    );
}

// ==================== issue #731: ignore cargo-mutants output ====================
#[test]
fn gitignore_excludes_cargo_mutants_output_dirs() {
    let gitignore = read(".gitignore");
    let entries: Vec<&str> = gitignore.lines().map(str::trim).collect();
    assert!(
        entries.contains(&"mutants.out/"),
        ".gitignore must exclude mutants.out/"
    );
    assert!(
        entries.contains(&"mutants.out.old/"),
        ".gitignore must exclude mutants.out.old/"
    );
}

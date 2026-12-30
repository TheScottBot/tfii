//! macOS's real answers about real processes, each a child of the test's
//! own. Nothing here needs a certificate, a keychain or a browser: a program
//! of macOS's own, signed by Apple, stands for a rightly signed one, and
//! this test's own executable for an ad hoc one.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc;

use tfii_provider_contract::fixtures::ScratchDirectory;
use tfii_provider_contract::spawned_child::SpawnedChild;
use tfii_provider_contract::waits::receive_within_backstop;

use super::{
    AuditToken, KernelSignature, ProgramDoubt, RunningProcesses, calls, check_connected_program,
    code_of, doubt_of, is_one_of, own_signature, requirement, vendor_requirement,
};
use crate::starter::ProcessFacts;
use crate::{CertificateHash, OwnSignature, VendorPrograms};

/// A child that waits on its standard input, stopped when dropped.
struct WaitingChild {
    child: SpawnedChild,
    input: ChildStdin,
    output: mpsc::Receiver<String>,
}

impl WaitingChild {
    fn start(command: &mut Command) -> Self {
        let mut child = SpawnedChild::spawn(command.stdin(Stdio::piped()).stdout(Stdio::piped()));
        let input = child.stdin.take().expect("piped");
        let lines = BufReader::new(child.stdout.take().expect("piped")).lines();
        let (heard, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = heard.send(line);
            }
        });
        Self {
            child,
            input,
            output,
        }
    }

    fn say(&mut self, line: &str) {
        writeln!(self.input, "{line}").expect("written");
    }

    /// The next line it writes, which also shows it has come that far.
    fn hear(&self) -> String {
        receive_within_backstop("the child's next line", &self.output)
    }

    /// As the kernel would give it for a socket the child connected.
    fn token(&self) -> AuditToken {
        token_of(self.child.id())
    }

    fn stop(&mut self) {
        self.child.kill().expect("its own child");
        self.child.wait().expect("its own child");
    }
}

/// The two of a token's words that name the process: its id, and the number
/// of the program it runs.
fn token_of(process_id: u32) -> AuditToken {
    let version = calls::program_numbers(process_id).expect("running").own;
    let mut words = [0; 8];
    words[5] = process_id;
    words[7] = u32::from_ne_bytes(version.to_ne_bytes());
    AuditToken(words)
}

const CAT_IDENTIFIER: &str = "com.apple.cat";

fn a_program_of_apples() -> (WaitingChild, CertificateHash) {
    let mut cat = WaitingChild::start(&mut Command::new("/bin/cat"));
    cat.say("ready");
    assert_eq!(cat.hear(), "ready");
    let code = code_of(i32::try_from(cat.child.id()).expect("small")).expect("running");
    let certificate = calls::signing_certificate(&code)
        .expect("readable")
        .expect("Apple signs it");
    (cat, certificate)
}

const WAIT_FOR_A_LINE: &str = "TFII_TEST_WAIT_FOR_A_LINE";

/// Not a test of its own: what a copy of this executable does when a test
/// below starts it.
#[test]
fn the_copy_waits_when_asked_to() {
    if std::env::var_os(WAIT_FOR_A_LINE).is_some() {
        println!("\nready");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

/// A copy of this executable, running, in a folder of its own.
struct RunningCopy {
    running: WaitingChild,
    program: PathBuf,
    _folder: ScratchDirectory,
}

impl RunningCopy {
    fn start() -> Self {
        let folder = ScratchDirectory::new();
        let program = folder.path().join("copy");
        std::fs::copy(std::env::current_exe().expect("known"), &program).expect("copied");
        let running = WaitingChild::start(
            Command::new(&program)
                .args(["--exact", "macos::tests::the_copy_waits_when_asked_to"])
                .arg("--nocapture")
                .env(WAIT_FOR_A_LINE, "yes"),
        );
        while running.hear() != "ready" {}
        Self {
            running,
            program,
            _folder: folder,
        }
    }

    fn doubt(&self) -> Option<ProgramDoubt> {
        check_connected_program(
            self.running.token(),
            "tfii.identity.test",
            CertificateHash([7; 20]),
        )
        .err()
    }
}

fn put_in_place_of(program: &Path, other: &str) {
    let partial = program.with_extension("partial");
    std::fs::copy(other, &partial).expect("copied");
    std::fs::rename(partial, program).expect("replaced");
}

#[test]
fn a_development_build_has_no_certificate() {
    assert_eq!(own_signature(), Ok(OwnSignature::WithoutCertificate));
}

#[test]
fn the_right_program_with_the_right_certificate_is_accepted() {
    let (cat, certificate) = a_program_of_apples();
    assert_eq!(
        check_connected_program(cat.token(), CAT_IDENTIFIER, certificate),
        Ok(())
    );
}

#[test]
fn another_identifier_with_the_right_certificate_is_refused() {
    let (cat, certificate) = a_program_of_apples();
    assert_eq!(
        check_connected_program(cat.token(), "com.apple.ls", certificate),
        Err(ProgramDoubt::AnotherProgram)
    );
}

#[test]
fn the_right_identifier_with_another_certificate_is_refused() {
    let (cat, CertificateHash(mut other)) = a_program_of_apples();
    other[19] ^= 1;
    assert_eq!(
        check_connected_program(cat.token(), CAT_IDENTIFIER, CertificateHash(other)),
        Err(ProgramDoubt::AnotherProgram)
    );
}

#[test]
fn a_program_without_a_certificate_is_refused() {
    assert_eq!(
        RunningCopy::start().doubt(),
        Some(ProgramDoubt::AnotherProgram)
    );
}

#[test]
fn a_program_whose_file_is_replaced_or_removed_is_told_apart() {
    let copy = RunningCopy::start();
    put_in_place_of(&copy.program, "/bin/cat");
    assert_eq!(copy.doubt(), Some(ProgramDoubt::Replaced));
    std::fs::remove_file(&copy.program).expect("removed");
    assert_eq!(copy.doubt(), Some(ProgramDoubt::Replaced));
}

#[test]
fn a_program_that_has_ended_is_gone() {
    let (mut cat, certificate) = a_program_of_apples();
    let token = cat.token();
    cat.stop();
    assert_eq!(
        check_connected_program(token, CAT_IDENTIFIER, certificate),
        Err(ProgramDoubt::Gone)
    );
}

/// Starts a child, says its id, and at the next line becomes `cat` in place,
/// as a program does that would pass for another. The child reads a pipe that
/// only its parent holds open, so it ends when the parent does.
const START_A_CHILD_THEN_BECOME_CAT: &str = r#"
    $| = 1;
    $^F = 255;
    pipe(my $kept_open, my $holding) or die;
    my $child = fork();
    if ($child == 0) { close $holding; open(STDIN, "<&", $kept_open) or die; exec "/bin/cat"; }
    print "$child\n";
    sysread(STDIN, my $line, length("become cat\n"));
    exec "/bin/cat";
"#;

/// The kernel facts the starter check rests on, and that a token taken
/// before a process becomes another program does not name it after.
#[test]
fn a_process_that_becomes_another_program_is_no_longer_the_one_that_started_its_child() {
    let (_cat, certificate) = a_program_of_apples();
    let mut parent = WaitingChild::start(
        Command::new("/usr/bin/perl").args(["-e", START_A_CHILD_THEN_BECOME_CAT]),
    );
    let child: u32 = parent.hear().parse().expect("a process id");
    let parent_id = parent.child.id();
    let started_by = calls::program_numbers(child).expect("running").starter;
    let token_before = parent.token();
    assert_eq!(RunningProcesses.version_of(parent_id), Some(started_by));

    parent.say("become cat");
    parent.say("ready");
    assert_eq!(parent.hear(), "ready");

    assert_ne!(RunningProcesses.version_of(parent_id), Some(started_by));
    assert_eq!(
        calls::program_numbers(child).expect("running").starter,
        started_by
    );
    assert_eq!(
        check_connected_program(token_before, CAT_IDENTIFIER, certificate),
        Err(ProgramDoubt::Gone)
    );
    assert_eq!(
        check_connected_program(parent.token(), CAT_IDENTIFIER, certificate),
        Ok(())
    );
}

#[test]
fn this_process_was_started_by_its_parent() {
    let parent = RunningProcesses.parent_id();
    assert!(RunningProcesses.version_of_starter().is_some());
    assert_eq!(
        RunningProcesses.version_of(parent),
        RunningProcesses.version_of_starter()
    );
}

#[test]
fn a_process_the_kernel_does_not_know_has_no_facts() {
    let (mut cat, _) = a_program_of_apples();
    let process_id = cat.child.id();
    cat.stop();
    assert_eq!(RunningProcesses.version_of(process_id), None);
    assert!(calls::kernel_signature(process_id).is_none());
}

#[test]
fn neither_apples_programs_nor_an_unsigned_one_pass_for_a_vendors() {
    let (cat, _) = a_program_of_apples();
    let copy = RunningCopy::start();
    let anyone = VendorPrograms {
        team: "",
        identifiers: &[CAT_IDENTIFIER],
    };
    assert!(!RunningProcesses.runs_one_of(cat.child.id(), &anyone));
    assert!(!RunningProcesses.runs_one_of(copy.running.child.id(), &anyone));
}

#[test]
fn the_kernels_facts_pass_only_all_together() {
    let programs = VendorPrograms {
        team: "ABCDE12345",
        identifiers: &["example.one", "example.two"],
    };
    let facts = |is_intact, is_developer_id, team: &str, identifier: &str| KernelSignature {
        is_intact,
        is_developer_id,
        identifier: identifier.to_owned(),
        team: team.to_owned(),
    };
    for (missing, signature, passes) in [
        (
            "nothing",
            facts(true, true, "ABCDE12345", "example.two"),
            true,
        ),
        (
            "intact",
            facts(false, true, "ABCDE12345", "example.two"),
            false,
        ),
        (
            "Developer ID",
            facts(true, false, "ABCDE12345", "example.two"),
            false,
        ),
        (
            "the team",
            facts(true, true, "ZZZZZ12345", "example.two"),
            false,
        ),
        (
            "the identifier",
            facts(true, true, "ABCDE12345", "example"),
            false,
        ),
    ] {
        assert_eq!(is_one_of(&signature, &programs), passes, "{missing}");
    }
}

#[test]
fn macos_reads_the_requirement_of_a_vendors_programs() {
    let programs = VendorPrograms {
        team: "ABCDE12345",
        identifiers: &["example.one", "example.two"],
    };
    let text = vendor_requirement(&programs);
    assert!(requirement(&text).is_some(), "{text}");
    assert!(
        text.ends_with("(identifier \"example.one\" or identifier \"example.two\")"),
        "{text}"
    );
}

/// `browser:add` checks a browser on the disk as the native host will when it
/// runs, so the packaging scripts' text and this one must stay the same.
#[test]
fn the_packaging_scripts_ask_the_same_of_a_browser() {
    let library =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packaging/macos/packaging-library.sh");
    let printed = Command::new("/bin/sh")
        .args([
            "-euc",
            r#". "$1"; developer_id_requirement "$2" "$3""#,
            "sh",
        ])
        .arg(library)
        .args(["ABCDE12345", "org.example.fork"])
        .output()
        .expect("sh runs");
    assert_eq!(
        String::from_utf8(printed.stdout).expect("text"),
        vendor_requirement(&VendorPrograms {
            team: "ABCDE12345",
            identifiers: &["org.example.fork"],
        })
    );
}

#[test]
fn only_an_answer_about_the_process_or_its_file_is_told_apart_from_another_program() {
    assert_eq!(doubt_of(-67065), ProgramDoubt::Gone);
    assert_eq!(doubt_of(100_003), ProgramDoubt::Gone);
    assert_eq!(doubt_of(-67034), ProgramDoubt::Replaced);
    assert_eq!(doubt_of(100_002), ProgramDoubt::Replaced);
    for another in [-67050, -67062, -67061, 1] {
        assert_eq!(doubt_of(another), ProgramDoubt::AnotherProgram);
    }
}

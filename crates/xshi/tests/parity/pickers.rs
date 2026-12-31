//! The `fz` and `pk` picker builtins. Process ids reach the screen, so the
//! `pk` scenarios compare effects instead of picker frames.

use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};

use super::scenarios::parity;
use super::{Fixture, Live, key, run_scenario};

const CANDIDATES: &str = "alpha\nbeta\nalpha\n";

parity!(
    fuzzy_builtin_filter_pipeline_lookup_and_redirections,
    Fixture::new()
        .file("candidates", CANDIDATES)
        .executable("bin/fz", "#!/bin/sh\nprintf external-fz\n"),
    |sh: &mut Live| {
        sh.line("set PATH /missing");
        for (label, line) in [
            ("pipeline", "printf 'alpha\\nbeta\\nalpha\\n' | fz --show-matches=alp > selected"),
            ("input", "fz -e beta < candidates > selected"),
            ("substitution", "printf '<%s>\\n' \"$(printf 'alpha\\nbeta\\n' | fz -e alp)\" > selected"),
            ("chained", "printf 'alpha\\nbeta\\n' | fz -e alp | fz -e a > selected"),
            ("lookup", "command -v fz > selected"),
            ("alias", "alias pick fz -e alp"),
            ("aliased", "pick < candidates > selected"),
            ("variable", "set picker fz"),
            ("expanded", "command command $picker -e beta < candidates > selected"),
            ("explicit_path", "./bin/fz > selected"),
        ] {
            sh.line(line);
            sh.frame(label);
            sh.effect_file(label, "selected");
        }
        sh.line("fz --unknown < candidates 2> error; echo $?");
        sh.frame("invalid_option");
    }
);

parity!(
    fuzzy_builtin_interaction_uses_tty_and_recovers_after_selection_cancel,
    Fixture::new().file("candidates", "alpha\nbeta\n"),
    |sh: &mut Live| {
        for (label, line) in [
            ("pipeline", "printf 'alpha\\nbeta\\n' | fz > selected"),
            ("input", "fz < candidates > selected"),
            ("substitution", "printf '<%s>\\n' \"$(printf 'alpha\\nbeta\\n' | fz)\" > selected"),
            ("piped_on", "printf 'alpha\\nbeta\\n' | fz | fz -e beta > selected"),
        ] {
            open_picker(sh, line);
            sh.frame(label);
            sh.text("bet");
            sh.keys_to_prompt(key::ENTER);
            sh.effect_file(label, "selected");
        }
        sh.line_until("fz --multi < candidates > selected", "selected]");
        sh.frame("multi");
        sh.keys_to_prompt(key::CTRL_C);
        sh.frame("cancelled");
        sh.effect_file("cancelled", "selected");
    }
);

parity!(
    fuzzy_builtin_substitution_restores_once_with_tostop_enabled,
    Fixture::new()
        .launcher("stty tostop; exec \"$1\"")
        .file("candidates", "alpha\nbeta\n"),
    |sh: &mut Live| {
        open_picker(sh, "printf '<%s>\\n' \"$(printf 'alpha\\nbeta\\n' | fz)\" > selected");
        sh.text("bet");
        sh.keys_to_prompt(key::ENTER);
        sh.effect_file("selected", "selected");
        sh.line("echo restored");
        sh.frame_rows_containing("restored", "restored");
    }
);

parity!(
    fuzzy_builtin_queued_selection_and_shell_tail_are_ordered_once,
    Fixture::new().file("candidates", "alpha\nbeta\n"),
    |sh: &mut Live| {
        sh.send_raw(b"fz < candidates > selected\rbet\recho $((12345+67890))\r");
        sh.wait_screen_contains("80235");
        sh.wait_prompt();
        sh.effect_file("selected", "selected");
        sh.line("echo settled");
        sh.frame_rows_containing("settled", "settled");
    }
);

parity!(
    fuzzy_builtin_queued_substitution_in_wholeline_builtin,
    Fixture::new()
        .file("candidates", "alpha\nbeta\n")
        .dir("alpha")
        .dir("beta"),
    |sh: &mut Live| {
        sh.send_raw(b"cd \"$(fz < candidates)\"\rbet\recho $((12345+67890))\r");
        sh.wait_screen_contains("80235");
        sh.wait_prompt();
        sh.line("pwd");
        sh.frame_rows_containing("directory", "/beta");
    }
);

parity!(
    fuzzy_builtin_paste_controls_remain_query_text_and_cancel_has_no_output,
    Fixture::new().file("candidates", "alpha\nbeta\n"),
    |sh: &mut Live| {
        sh.line_until("fz --multi < candidates > selected", "selected]");
        sh.send_raw(b"\x1b[200~alpha\r\x03\x1b[201~");
        sh.wait_screen_contains("> alpha");
        sh.keys_to_prompt(key::CTRL_C);
        sh.effect_file("selected", "selected");
        sh.line("echo pasted-safe");
        sh.frame_rows_containing("usable", "pasted-safe");
    }
);

parity!(
    process_picker_refuses_dynamic_and_out_of_line_placements_before_effects,
    Fixture::new(),
    |sh: &mut Live| {
        for (label, line) in [
            ("redirected", "pk worker >refused"),
            ("piped", "pk worker | true"),
            ("substituted", "echo \"$(pk worker)\" >refused"),
            ("dynamic", "set target pk; $target worker >refused"),
            ("wrapped", "command pk worker >refused"),
            ("no_query", "pk"),
            ("bad_port", "pk -p 0"),
            ("help", "pk --help"),
            ("unknown_option", "pk --unknown"),
        ] {
            sh.line(line);
            sh.frame(label);
        }
        sh.effect_listing("home", ".");
    }
);

struct Target(Child);

impl Target {
    fn start(label: &str) -> Self {
        Self(
            Command::new("/bin/sh")
                .args(["-c", "read unused", label])
                .stdin(Stdio::piped())
                .spawn()
                .expect("start picker target"),
        )
    }

    fn running(&mut self) -> String {
        self.0.try_wait().expect("poll picker target").is_none().to_string()
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn open_picker(sh: &mut Live, line: &str) {
    sh.text(line);
    sh.send_raw(key::ENTER);
    sh.wait_screen("picker rows", |screen| {
        (0..screen.row_count()).any(|row| screen.row(row).is_some_and(|text| text.trim() == "beta"))
    });
}

/// The process that Enter signals.
fn first_process(screen: &ptytest::ScreenSnapshot) -> Option<u32> {
    (0..screen.row_count()).find_map(|row| {
        let text = screen.row(row)?;
        text.trim().strip_prefix("[ ] ")?.split_whitespace().next()?.parse().ok()
    })
}

/// The rows are all processes of the user, so a test may press Enter only once
/// the first one is its target.
fn open_process_picker(sh: &mut Live, line: &str, pid: u32) {
    sh.text(line);
    sh.send_raw(key::ENTER);
    sh.wait_screen("the target process comes first", |screen| first_process(screen) == Some(pid));
}

parity!(
    process_picker_cancel_no_match_and_explicit_term_kill_acceptance,
    Fixture::new().size(24, 120),
    |sh: &mut Live| {
        for (name, option) in [("term", ""), ("kill", "-9 ")] {
            let label = format!("pk-target-{}-{name}", std::process::id());
            let mut target = Target::start(&label);
            let pid = target.0.id();
            let command = format!("pk {option}{label}");
            open_process_picker(sh, &command, pid);
            sh.keys_to_prompt(key::CTRL_C);
            sh.effects.push((format!("{name}_survives_cancel"), target.running()));
            open_process_picker(sh, &command, pid);
            // The match is fuzzy: plain letters can also be found in the long
            // command line of a process that this test does not own.
            sh.text("\u{2205}");
            sh.wait_screen("no process matches", |screen| first_process(screen).is_none());
            sh.keys_to_prompt(key::ENTER);
            sh.effects.push((format!("{name}_survives_no_match"), target.running()));
            open_process_picker(sh, &command, pid);
            sh.keys_to_prompt(key::ENTER);
            let sent = sh.screen_text().contains(&format!("pk: {pid}: {} signal sent", name.to_uppercase()));
            sh.effects.push((format!("{name}_reported"), sent.to_string()));
            let status = target.0.wait().expect("reap picker target");
            sh.effects.push((format!("{name}_signal"), format!("{:?}", status.signal())));
            sh.line("echo status:$?");
            sh.frame_rows_containing(name, "status:0");
        }
    }
);

parity!(
    process_picker_tiny_terminal_refuses_acceptance_without_signaling,
    Fixture::new().size(3, 19),
    |sh: &mut Live| {
        let label = format!("pk-tiny-{}", std::process::id());
        let mut target = Target::start(&label);
        sh.line(&format!("pk {label}"));
        sh.effects.push(("survives".to_owned(), target.running()));
        sh.line("c");
        sh.line("echo ok:$?");
        sh.frame_rows_containing("usable", "ok:0");
    }
);

fn held_name() -> String {
    format!("pk-held-{}", std::process::id())
}

parity!(
    process_picker_can_kill_a_suspended_child_and_fg_reaps_it,
    Fixture::new().size(24, 120).executable(
        &format!("bin/{}", held_name()),
        "#!/bin/sh\necho $$ > held-pid\necho held-ready\nread unused\n",
    ),
    |sh: &mut Live| {
        sh.line_until(&format!("./bin/{}", held_name()), "held-ready");
        sh.keys_to_prompt(key::CTRL_Z);
        let pid = std::fs::read_to_string(sh.home().join("held-pid"))
            .expect("read the suspended pid")
            .trim()
            .parse()
            .expect("suspended pid");
        open_process_picker(sh, &format!("pk -9 {}", held_name()), pid);
        sh.keys_to_prompt(key::ENTER);
        sh.line("fg");
        let resumed = sh.screen_text().contains("resuming:");
        sh.effects.push(("resumed".to_owned(), resumed.to_string()));
        sh.line("c");
        sh.line("fg");
        sh.frame_rows_containing("no_job", "no suspended job");
    }
);

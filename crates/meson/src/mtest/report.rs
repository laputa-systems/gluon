//! What `meson test` prints, and the logs it leaves in `meson-logs`.

use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use deser_value::{Map, Value};

use super::outcome::{Judgement, TestResult};
use super::{Finished, Run, TestOptions};
use crate::install::shell_quote;

const RULE_WIDTH: usize = 78;
/// The length of the longest result name.
const RESULT_WIDTH: usize = 14;

/// Prints a line. A closed stdout must not stop the run, because that would
/// leave tests behind.
pub fn say(line: &str) {
    let mut stdout = io::stdout().lock();
    let _ = writeln!(stdout, "{line}").and_then(|()| stdout.flush());
}

pub struct Report {
    total: usize,
    printed: usize,
    /// The numbers that verbose tests got when they started.
    numbers: Vec<Option<usize>>,
    title_width: usize,
    timeout_width: usize,
    quiet: bool,
    print_errorlogs: bool,
    max_lines: usize,
    split_output: bool,
    counts: [usize; 7],
    /// Interrupted tests are no news once `--maxfail` stopped the run.
    interrupts_expected: bool,
    bad_lines: Vec<String>,
    log: File,
    log_path: PathBuf,
    json: File,
}

/// Which line of the summary counts a result.
fn counter(result: TestResult) -> usize {
    match result {
        TestResult::Ok => 0,
        TestResult::ExpectedFail => 1,
        TestResult::Fail | TestResult::Error | TestResult::Interrupt => 2,
        TestResult::UnexpectedPass => 3,
        TestResult::Skip => 4,
        TestResult::Timeout => 6,
    }
}

const COUNTERS: [&str; 7] =
    ["Ok:", "Expected Fail:", "Fail:", "Unexpected Pass:", "Skipped:", "Ignored:", "Timeout:"];

impl Report {
    pub fn open(options: &TestOptions, build_dir: &Path, name: String, runs: &[Run]) -> Result<Self, String> {
        let logs = build_dir.join("meson-logs");
        std::fs::create_dir_all(&logs).map_err(|e| format!("Cannot create {}: {e}", logs.display()))?;
        let create = |extension: &str| {
            let path = logs.join(format!("{name}.{extension}"));
            match File::create(&path) {
                Ok(file) => Ok((path, file)),
                Err(e) => Err(format!("Cannot write {}: {e}", path.display())),
            }
        };
        let (log_path, mut log) = create("txt")?;
        let (_, json) = create("json")?;
        let inherited: String =
            std::env::vars_os().map(|(name, value)| assignment(&name, &value)).collect();
        write_log(&mut log, &format!("Log of Meson test suite run\n\nInherited environment: {inherited}\n\n"));
        Ok(Self {
            total: runs.len(),
            printed: 0,
            numbers: vec![None; runs.len()],
            title_width: runs.iter().map(|run| run.title.chars().count()).max().unwrap_or(0),
            timeout_width: runs
                .iter()
                .map(|run| (run.timeout.unwrap_or(99.0) as u64).to_string().len())
                .max()
                .unwrap_or(0),
            quiet: options.quiet,
            print_errorlogs: options.print_errorlogs,
            max_lines: options.max_lines,
            split_output: options.split_output,
            counts: [0; 7],
            interrupts_expected: false,
            bad_lines: Vec::new(),
            log,
            log_path,
            json,
        })
    }

    pub fn expect_interrupts(&mut self) {
        self.interrupts_expected = true;
    }

    /// Failures as `--repeat` and `--maxfail` count them.
    pub fn failures(&self) -> usize {
        self.counts[counter(TestResult::Fail)]
    }

    pub fn failed(&self) -> bool {
        [TestResult::Fail, TestResult::UnexpectedPass, TestResult::Timeout]
            .into_iter()
            .any(|result| self.counts[counter(result)] > 0)
    }

    pub fn started(&mut self, run: &Run, index: usize) {
        if !run.verbose || run.argv.is_none() {
            return;
        }
        let line = self.line(run, index, "RUNNING");
        say(&line);
        say(&format!(">>> {}", command_line(run)));
        if run.echoes() {
            say(&rule("output", '-'));
        }
    }

    pub fn finished(&mut self, run: &Run, index: usize, finished: &Finished) {
        let result = finished.judgement.result;
        self.counts[counter(result)] += 1;
        let seconds = finished.duration.as_secs_f64();
        let width = self.timeout_width + 3;
        let mut outcome = format!("{:RESULT_WIDTH$} {seconds:width$.2}s", result.name());
        let details = details(finished);
        if !details.is_empty() {
            let _ = write!(outcome, "   {details}");
        }
        let line = self.line(run, index, &outcome);
        let bad = result.is_bad() && !(result == TestResult::Interrupt && self.interrupts_expected);
        if bad {
            self.bad_lines.push(line.clone());
        }
        self.print(run, finished, &line, bad);
        self.write(run, index, finished);
    }

    fn print(&self, run: &Run, finished: &Finished, line: &str, bad: bool) {
        let result = finished.judgement.result;
        if self.quiet && result.is_ok() {
            return;
        }
        let show_log = run.verbose || self.print_errorlogs;
        if run.echoes() && run.argv.is_some() {
            say(&rule("", '-'));
            say(line);
        } else {
            for subtest in &finished.judgement.subtests {
                if run.verbose || (self.print_errorlogs && subtest.result.is_bad()) {
                    say(&format!("| {} {}", subtest.name, subtest.result.name()));
                    if let Some(explanation) = &subtest.explanation {
                        say(&format!("  Reason: {explanation}"));
                    }
                }
            }
            say(line);
            if bad && !run.verbose && run.argv.is_some() {
                say(&format!(">>> {}", command_line(run)));
            }
            if show_log && (run.verbose || bad) {
                let log = shown_log(run, finished);
                let lines: Vec<&str> = log.lines().collect();
                if !lines.is_empty() {
                    say(&rule("output", '-'));
                    if run.verbose || lines.len() < self.max_lines {
                        say(log.trim_end_matches('\n'));
                    } else {
                        say(&format!("Listing only the last {} lines from a long log.", self.max_lines));
                        say(&lines[lines.len() - self.max_lines..].join("\n"));
                    }
                    say(&rule("", '-'));
                }
            }
        }
        for warning in &finished.judgement.warnings {
            say(warning);
        }
        if run.verbose || result.is_bad() {
            say("");
        }
    }

    /// `number/total title outcome`, aligned with the other tests.
    fn line(&mut self, run: &Run, index: usize, outcome: &str) -> String {
        let number = *self.numbers[index].get_or_insert_with(|| {
            self.printed += 1;
            self.printed
        });
        let width = self.total.to_string().len();
        let padding = " ".repeat(self.title_width - run.title.chars().count() + 1);
        format!("{number:width$}/{} {}{padding}{outcome}", self.total, run.title)
    }

    fn write(&mut self, run: &Run, index: usize, finished: &Finished) {
        let start = finished.start.duration_since(UNIX_EPOCH).unwrap_or_default();
        let (stdout, stderr) = (&finished.stdout, with_errors(&finished.stderr, &finished.judgement));

        let day = start.as_secs() % 86400;
        let mut entry = format!(
            "{}\ntest:         {}\nstart time:   {:02}:{:02}:{:02}\nduration:     {:.2}s\nresult:       {}\n",
            rule(&format!("{}/{}", self.numbers[index].unwrap_or(0), self.total), '='),
            run.title,
            day / 3600,
            day / 60 % 60,
            day % 60,
            finished.duration.as_secs_f64(),
            status_text(finished.status),
        );
        if run.argv.is_some() {
            let _ = writeln!(entry, "command:      {}", command_line(run));
        }
        for (name, output) in [(if self.split_output { "stdout" } else { "output" }, stdout), ("stderr", &stderr)] {
            if !output.is_empty() {
                let _ = write!(entry, "{}\n{output}", rule(name, '-'));
            }
        }
        let _ = write!(entry, "{}\n\n", rule("", '='));
        write_log(&mut self.log, &entry);

        let mut json = Map::new();
        json.insert("name", run.title.clone());
        json.insert("stdout", stdout.clone());
        json.insert("result", finished.judgement.result.name());
        json.insert("is_fail", finished.judgement.result.is_bad());
        json.insert("starttime", start.as_secs_f64());
        json.insert("duration", finished.duration.as_secs_f64());
        json.insert("returncode", i64::from(finished.status));
        let mut env = Map::new();
        for (name, value) in &run.env {
            env.insert(name.to_string_lossy().into_owned(), value.to_string_lossy().into_owned());
        }
        json.insert("env", env);
        let command = run.argv.as_ref().map(|argv| {
            argv.iter().map(|word| word.to_string_lossy().into_owned()).collect::<Vec<_>>()
        });
        json.insert("command", command);
        if !stderr.is_empty() {
            json.insert("stderr", stderr);
        }
        let line = deser_json::to_string(&Value::from(json)).expect("a string-keyed map is JSON");
        write_log(&mut self.json, &format!("{line}\n"));
    }

    pub fn close(mut self, options: &TestOptions) {
        let mut summary = String::from("\n");
        for (name, count) in COUNTERS.iter().zip(self.counts) {
            if count > 0 || matches!(*name, "Ok:" | "Fail:") {
                let _ = writeln!(summary, "{name:19}{count:<4}");
            }
        }
        let failures = format!("\nSummary of Failures:\n\n{}\n", self.bad_lines.join("\n"));
        if !self.bad_lines.is_empty() {
            write_log(&mut self.log, &failures);
            if options.print_errorlogs || options.verbose {
                say(&failures);
            }
        }
        write_log(&mut self.log, &summary);
        say(&summary);
        say(&format!("Full log written to {}", self.log_path.display()));
    }
}

/// A full disk must not stop the run either.
fn write_log(file: &mut File, text: &str) {
    if let Err(e) = file.write_all(text.as_bytes()) {
        eprintln!("Cannot write the test log: {e}");
    }
}

fn rule(title: &str, dash: char) -> String {
    let title = if title.is_empty() { String::new() } else { format!(" {title} ") };
    let left = RULE_WIDTH.saturating_sub(title.len()) / 2;
    let right = RULE_WIDTH.saturating_sub(title.len() + left);
    let dashes = |count| std::iter::repeat_n(dash, count).collect::<String>();
    format!("{}{title}{}", dashes(left), dashes(right))
}

fn assignment(name: &OsStr, value: &OsStr) -> String {
    format!("{}={} ", name.to_string_lossy(), shell_quote(&value.to_string_lossy()))
}

/// The command with the variables that differ from the inherited ones.
fn command_line(run: &Run) -> String {
    let env = run.env.iter().filter(|(name, value)| std::env::var_os(name).as_ref() != Some(value));
    let mut line: String = env.map(|(name, value)| assignment(name, value)).collect();
    let words: Vec<String> =
        run.argv.iter().flatten().map(|word| shell_quote(&word.to_string_lossy())).collect();
    line.push_str(&words.join(" "));
    line
}

fn with_errors(stderr: &str, judgement: &Judgement) -> String {
    let mut text = stderr.to_string();
    for error in &judgement.errors {
        text.push_str(error);
        text.push('\n');
    }
    text
}

fn shown_log(run: &Run, finished: &Finished) -> String {
    let stderr = with_errors(&finished.stderr, &finished.judgement);
    let stdout = if run.protocol.parses_output() { "" } else { finished.stdout.as_str() };
    if stderr.is_empty() {
        return stdout.to_string();
    }
    let heading = if stdout.is_empty() { "" } else { "stdout:\n" };
    format!("{heading}{stdout}stderr:\n{stderr}")
}

fn details(finished: &Finished) -> String {
    if finished.status != 0 {
        return status_text(finished.status);
    }
    let subtests = &finished.judgement.subtests;
    if subtests.is_empty() {
        return String::new();
    }
    let passed = subtests.iter().filter(|subtest| subtest.result.is_ok()).count();
    let ran = subtests.iter().filter(|subtest| subtest.result != TestResult::Skip).count();
    if passed == ran {
        format!("{passed} subtests passed")
    } else {
        format!("{passed}/{ran} subtests passed")
    }
}

fn signal_name(number: i32) -> String {
    let name = signal_hook::low_level::signal_name(number);
    name.map_or("SIGinvalid".to_string(), str::to_string)
}

fn status_text(status: i32) -> String {
    if status < 0 {
        return format!("killed by signal {} {}", -status, signal_name(-status));
    }
    // A shell reports a program that a signal ended this way.
    match status - 128 {
        ..=0 => format!("exit status {status}"),
        signal @ 1..32 => format!("(exit status {status} or signal {signal} {})", signal_name(signal)),
        _ => format!("(exit status {status} or {status:#x})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_read_as_a_shell_user_expects() {
        assert_eq!(status_text(3), "exit status 3");
        assert_eq!(status_text(128), "exit status 128");
        assert_eq!(status_text(-15), "killed by signal 15 SIGTERM");
        assert_eq!(status_text(139), "(exit status 139 or signal 11 SIGSEGV)");
        assert_eq!(status_text(255), "(exit status 255 or 0xff)");
    }
}

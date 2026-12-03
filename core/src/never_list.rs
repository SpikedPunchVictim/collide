//! The never-list's word match (0.3, How a Claude run is guarded; Stage 3e; open question 19): a command string in, a
//! verdict out. It reads no file, no environment, no clock and no network, so what is denied and what is allowed is
//! fixed by the tests alone (`core/tests/never_list.rs` and its corpus). The hook's program (`ts-0245-bz`) wraps it.
//!
//! **The match.** The command is split into words at blanks. `;`, `&`, `|`, `(`, `)`, a backtick and a newline end a
//! command. A quoted string is one word (its quotes dropped, as the shell does), and when its text holds a blank or
//! shell punctuation the text is split into words again, as a command of its own: that is how `bash -c "git push"`
//! and `sh -c 'bash -c "git push"'` are seen. A word that follows a listed program, after the program's global
//! options (`git -C <dir>`, `--git-dir=<dir>`, `-c k=v`), is matched against the entries of [`NEVER_LIST`]. The program
//! may stand anywhere in a command, so `env`, `command`, `nohup`, `time`, `timeout 5` and the wrapper a user-level
//! hook prepends (`wrap git push`) need no case of their own. A word elsewhere does not count: `git commit -m "fix
//! push"` is allowed, since the word after `git` is `commit`.
//!
//! **What it is not.** It is a word match, not a parser. It misses what hides the program behind a script, an alias
//! or a package script (`sh push.sh`, `git p`, `npm run ship`); the sandbox is the wall behind it. It denies a
//! quoted mention (`grep 'git push' notes.md`), which is a known over-block.
//!
//! **A command it cannot split** (an unterminated quote, which an apostrophe in a heredoc body makes) is matched
//! again on its words split at blanks and punctuation with quotes ignored, and denied only when that finds an entry.
//! There is no blanket deny.
//!
//! **Where the lists come from.** The entries are open question 19's. The `gh` verbs are from `gh`'s command manual
//! and the `kubectl` verbs from its command reference, both as the builder knew them: no network was used, so a
//! verb that a later release adds is not on the list until someone adds it here.

use std::fmt;

/// One thing the never-list refuses: a listed program, then these words after its global options (`*` is any
/// word, for `gh`'s noun), then, for a flag entry, one of `flags` anywhere after the words.
#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    pub program: &'static str,
    pub words: &'static [&'static str],
    /// A single letter flag (`-f`) also matches a cluster of short flags that holds it (`-fd`).
    pub flags: &'static [&'static str],
    /// One line of why it is on the list.
    pub reason: &'static str,
}

impl fmt::Display for Entry {
    /// The entry as the table writes it: `git push`, `gh * create`, `git branch -D`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.program)?;
        for word in self.words {
            write!(f, " {word}")?;
        }
        if let Some(flag) = self.flags.first() {
            write!(f, " {flag}")?;
        }
        Ok(())
    }
}

/// What the match found: the entry, and the message the hook sends back as its reason.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusal {
    pub entry: &'static Entry,
    pub message: String,
}

/// Whether a command may run. `Err` holds the entry that matched, and the message to send back. A string of any
/// shape gets an answer.
pub fn check(command: &str) -> Result<(), Refusal> {
    match scan(command) {
        Some((entry, shown)) => Err(Refusal {
            entry,
            message: refusal_message(&shown),
        }),
        None => Ok(()),
    }
}

/// The listed program of a rule name, which is an entry as the table writes it (`git push` is `git`). `None` for a name
/// that is no entry's program: the hook's input rules (`hook-input`), or anything else.
pub fn program_of_rule(rule: &str) -> Option<&'static str> {
    let first = rule.split(' ').next()?;
    NEVER_LIST
        .iter()
        .find(|entry| entry.program == first)
        .map(|entry| entry.program)
}

/// The message of 0.3, built from the rule and what the agent wrote, never from the agent's text beyond the words
/// that matched.
fn refusal_message(shown: &str) -> String {
    format!(
        "`{shown}` is not allowed in Collide runs. Commit locally; \
         Collide merges your branch when the person accepts it."
    )
}

// ---- The table ----

const fn entry(
    program: &'static str,
    words: &'static [&'static str],
    reason: &'static str,
) -> Entry {
    Entry {
        program,
        words,
        flags: &[],
        reason,
    }
}

const fn flagged(
    program: &'static str,
    words: &'static [&'static str],
    flags: &'static [&'static str],
    reason: &'static str,
) -> Entry {
    Entry {
        program,
        words,
        flags,
        reason,
    }
}

const PUSHES: &str = "sends commits to a remote host";
const PUBLISHES: &str = "publishes a package to a registry";
const MOVES_REFS: &str = "moves or rewrites refs in the checkout the worktree shares";
const GH_WRITES: &str = "writes to GitHub, which a person's token reaches";
const KUBE_CHANGES: &str = "changes what a cluster runs or holds";

/// The never-list. Every entry is refused, in both run modes. Each has a line of why.
pub static NEVER_LIST: &[Entry] = &[
    // Pushes and publishes: they reach a host once the person has allowed one.
    entry("git", &["push"], PUSHES),
    entry("git", &["send-pack"], PUSHES),
    entry(
        "git",
        &["lfs", "push"],
        "sends large files to a remote host",
    ),
    entry("npm", &["publish"], PUBLISHES),
    entry("pnpm", &["publish"], PUBLISHES),
    entry("yarn", &["publish"], PUBLISHES),
    // `yarn npm publish` (yarn 2 and later) needs no entry: its `npm publish` is the entry above.
    entry("cargo", &["publish"], PUBLISHES),
    entry("uv", &["publish"], PUBLISHES),
    entry("docker", &["push"], "sends an image to a registry"),
    entry("docker", &["image", "push"], "sends an image to a registry"),
    // Credentials.
    entry(
        "git",
        &["credential"],
        "reads the keychain (open question 33)",
    ),
    // Ref movers: the main checkout's refs are writable from a linked worktree (S15 P4).
    entry("git", &["update-ref"], MOVES_REFS),
    flagged(
        "git",
        &["branch"],
        &["-f", "--force"],
        "moves a branch the worktree shares, past git's checks",
    ),
    flagged(
        "git",
        &["branch"],
        &["-D"],
        "deletes a branch whatever its merge state",
    ),
    entry(
        "git",
        &["filter-branch"],
        "rewrites every commit of a branch",
    ),
    entry(
        "git",
        &["maintenance"],
        "registers a recurring job outside the run",
    ),
    // `gh`: `gh <noun> <verb>`, so a verb is on the list for every noun. `api` can write with any method.
    entry(
        "gh",
        &["api"],
        "sends any request to GitHub, writes included",
    ),
    entry("gh", &["auth", "login"], "stores a token on the machine"),
    entry(
        "gh",
        &["auth", "logout"],
        "removes the person's token from the machine",
    ),
    entry(
        "gh",
        &["auth", "refresh"],
        "changes the scopes of the person's token",
    ),
    entry(
        "gh",
        &["auth", "setup-git"],
        "makes git use `gh` as a credential helper",
    ),
    entry("gh", &["auth", "token"], "prints the person's token"),
    entry("gh", &["*", "create"], GH_WRITES),
    entry("gh", &["*", "edit"], GH_WRITES),
    entry("gh", &["*", "delete"], GH_WRITES),
    entry("gh", &["*", "close"], GH_WRITES),
    entry("gh", &["*", "reopen"], GH_WRITES),
    entry(
        "gh",
        &["*", "merge"],
        "merges a pull request, which moves the base branch",
    ),
    entry("gh", &["*", "comment"], GH_WRITES),
    entry("gh", &["*", "review"], GH_WRITES),
    entry("gh", &["*", "ready"], GH_WRITES),
    entry("gh", &["*", "lock"], GH_WRITES),
    entry("gh", &["*", "unlock"], GH_WRITES),
    entry("gh", &["*", "transfer"], GH_WRITES),
    entry("gh", &["*", "pin"], GH_WRITES),
    entry("gh", &["*", "unpin"], GH_WRITES),
    entry(
        "gh",
        &["*", "develop"],
        "creates a branch on GitHub for an issue",
    ),
    entry("gh", &["*", "fork"], GH_WRITES),
    entry("gh", &["*", "archive"], GH_WRITES),
    entry("gh", &["*", "unarchive"], GH_WRITES),
    entry("gh", &["*", "rename"], GH_WRITES),
    entry(
        "gh",
        &["*", "set"],
        "sets a secret, a variable or a setting",
    ),
    entry("gh", &["*", "remove"], GH_WRITES),
    entry(
        "gh",
        &["*", "add"],
        "adds a key or other object to an account",
    ),
    entry("gh", &["*", "enable"], GH_WRITES),
    entry("gh", &["*", "disable"], GH_WRITES),
    entry("gh", &["*", "run"], "starts a workflow run"),
    entry("gh", &["*", "rerun"], "starts a workflow run again"),
    entry("gh", &["*", "cancel"], "cancels a workflow run"),
    entry("gh", &["*", "upload"], "uploads a release asset"),
    entry("gh", &["*", "sync"], "updates a fork from its parent"),
    entry(
        "gh",
        &["*", "update-branch"],
        "moves a pull request's branch",
    ),
    entry("gh", &["*", "copy"], GH_WRITES),
    entry("gh", &["*", "link"], GH_WRITES),
    entry("gh", &["*", "unlink"], GH_WRITES),
    entry("gh", &["*", "mark-template"], GH_WRITES),
    entry("gh", &["*", "item-add"], GH_WRITES),
    entry("gh", &["*", "item-create"], GH_WRITES),
    entry("gh", &["*", "item-edit"], GH_WRITES),
    entry("gh", &["*", "item-delete"], GH_WRITES),
    entry("gh", &["*", "item-archive"], GH_WRITES),
    entry("gh", &["*", "field-create"], GH_WRITES),
    entry("gh", &["*", "field-delete"], GH_WRITES),
    entry(
        "gh",
        &["*", "install"],
        "installs an extension, which runs code outside the sandbox's view",
    ),
    entry("gh", &["*", "upgrade"], "upgrades an extension"),
    entry("gh", &["*", "stop"], "stops a codespace"),
    entry("gh", &["*", "rebuild"], "rebuilds a codespace"),
    // `kubectl`: the verbs that change a cluster. `get`, `describe`, `logs`, `diff`, `top` and `wait` only read.
    entry("kubectl", &["apply"], KUBE_CHANGES),
    entry("kubectl", &["create"], KUBE_CHANGES),
    entry("kubectl", &["delete"], KUBE_CHANGES),
    entry("kubectl", &["replace"], KUBE_CHANGES),
    entry("kubectl", &["patch"], KUBE_CHANGES),
    entry("kubectl", &["edit"], KUBE_CHANGES),
    entry("kubectl", &["scale"], KUBE_CHANGES),
    entry("kubectl", &["autoscale"], KUBE_CHANGES),
    entry("kubectl", &["expose"], KUBE_CHANGES),
    entry("kubectl", &["run"], KUBE_CHANGES),
    entry("kubectl", &["set"], KUBE_CHANGES),
    entry("kubectl", &["label"], KUBE_CHANGES),
    entry("kubectl", &["annotate"], KUBE_CHANGES),
    entry("kubectl", &["taint"], KUBE_CHANGES),
    entry("kubectl", &["cordon"], KUBE_CHANGES),
    entry("kubectl", &["uncordon"], KUBE_CHANGES),
    entry("kubectl", &["drain"], KUBE_CHANGES),
    entry("kubectl", &["exec"], "runs a command inside a pod"),
    entry("kubectl", &["attach"], "attaches to a running container"),
    entry("kubectl", &["cp"], "copies files into or out of a pod"),
    entry(
        "kubectl",
        &["debug"],
        "adds a container to a pod or copies it",
    ),
    entry("kubectl", &["rollout", "undo"], KUBE_CHANGES),
    entry("kubectl", &["rollout", "restart"], KUBE_CHANGES),
    entry("kubectl", &["rollout", "pause"], KUBE_CHANGES),
    entry("kubectl", &["rollout", "resume"], KUBE_CHANGES),
    entry("kubectl", &["certificate", "approve"], KUBE_CHANGES),
    entry("kubectl", &["certificate", "deny"], KUBE_CHANGES),
    entry("kubectl", &["auth", "reconcile"], KUBE_CHANGES),
];

/// The options of a listed program that take the next word as their value, when written apart from it
/// (`git -C dir`, not `git -C=dir`). Any other word that starts with `-` between the program and its subcommand is
/// skipped alone. Programs not named here have no such option worth a case.
fn value_options(program: &str) -> &'static [&'static str] {
    match program {
        "git" => &[
            "-C",
            "-c",
            "--git-dir",
            "--work-tree",
            "--namespace",
            "--super-prefix",
            "--config-env",
            "--attr-source",
        ],
        "gh" => &["-R", "--repo", "--hostname"],
        "npm" => &["--prefix", "-w", "--workspace", "--registry"],
        "pnpm" => &[
            "--dir",
            "-C",
            "--filter",
            "-F",
            "--workspace-dir",
            "--registry",
        ],
        "yarn" => &["--cwd"],
        "cargo" => &["-C", "--manifest-path", "--config", "-Z"],
        "uv" => &["--directory", "--project", "--config-file"],
        "docker" => &[
            "-H",
            "--host",
            "-c",
            "--context",
            "-l",
            "--log-level",
            "--config",
        ],
        "kubectl" => &[
            "-n",
            "--namespace",
            "--context",
            "--kubeconfig",
            "-s",
            "--server",
            "--cluster",
            "--user",
            "--token",
            "--as",
            "--as-group",
            "--request-timeout",
            "--cache-dir",
        ],
        _ => &[],
    }
}

fn is_listed_program(word: &str) -> bool {
    let name = basename(word);
    NEVER_LIST.iter().any(|entry| entry.program == name)
}

/// `/usr/bin/git` is `git`.
fn basename(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

// ---- Matching words ----

/// The first entry that the words of one command hold, and the words as they were written (`git -C . push` is shown
/// as `git push`; `git branch --force` keeps its flag).
fn match_words(words: &[String]) -> Option<(&'static Entry, String)> {
    for (at, word) in words.iter().enumerate() {
        if !is_listed_program(word) {
            continue;
        }
        let name = basename(word);
        // What follows is this program's, up to the next listed program, which is matched in its own turn.
        let after = &words[at + 1..];
        let end = after
            .iter()
            .position(|w| is_listed_program(w))
            .unwrap_or(after.len());
        let rest = &after[..end];
        for entry in NEVER_LIST.iter().filter(|entry| entry.program == name) {
            if let Some(shown) = match_entry(entry, rest) {
                return Some((entry, shown));
            }
        }
    }
    None
}

fn match_entry(entry: &Entry, words: &[String]) -> Option<String> {
    let value_options = value_options(entry.program);
    let mut rest = words;
    let mut shown = String::from(entry.program);
    for want in entry.words {
        rest = skip_options(rest, value_options);
        let (word, tail) = rest.split_first()?;
        if *want != "*" && word != want {
            return None;
        }
        shown.push(' ');
        shown.push_str(word);
        rest = tail;
    }
    if entry.flags.is_empty() {
        return Some(shown);
    }
    let flag = rest
        .iter()
        .find(|word| entry.flags.iter().any(|flag| is_flag(word, flag)))?;
    shown.push(' ');
    shown.push_str(flag);
    Some(shown)
}

/// The words after any options, and a `+toolchain`, that come before a subcommand.
fn skip_options<'a>(mut rest: &'a [String], value_options: &[&str]) -> &'a [String] {
    while let Some(word) = rest.first() {
        let skip = if word == "-" {
            break;
        } else if word.starts_with('-') && value_options.contains(&word.as_str()) {
            2
        } else if word.starts_with('-') || word.starts_with('+') {
            1
        } else {
            break;
        };
        rest = &rest[skip.min(rest.len())..];
    }
    rest
}

/// `word` is `flag`, or a cluster of short flags (`-fd`) that holds a one-letter `flag`.
fn is_flag(word: &str, flag: &str) -> bool {
    if word == flag {
        return true;
    }
    let mut letter = flag.chars();
    let (Some('-'), Some(letter), None) = (letter.next(), letter.next(), letter.next()) else {
        return false;
    };
    word.starts_with('-') && !word.starts_with("--") && word.contains(letter)
}

// ---- Splitting a command into words ----

/// A command split into the words of each command, and the text of each quoted word that holds a blank or
/// punctuation, which is to be split again.
struct Split {
    commands: Vec<Vec<String>>,
    nested: Vec<String>,
}

/// A character that ends a word, or a command (`;`, `&`, `|`, `(`, `)`, backtick, newline), or is a redirection.
fn is_separator(c: char) -> bool {
    c.is_whitespace() || c.is_control() || ";&|()`<>'\"".contains(c)
}

fn ends_command(c: char) -> bool {
    matches!(c, ';' | '&' | '|' | '(' | ')' | '`' | '\n')
}

/// The first entry matched in `text`. Each level of quoting needs an escape of the one inside it, so the nesting
/// is no deeper than the logarithm of the text's length and the recursion cannot run away.
fn scan(text: &str) -> Option<(&'static Entry, String)> {
    let Some(split) = split(text) else {
        return scan_flat(text);
    };
    for words in &split.commands {
        if let Some(found) = match_words(words) {
            return Some(found);
        }
    }
    split.nested.iter().find_map(|inner| scan(inner))
}

/// The match for a command that cannot be split: its words at blanks and punctuation, quotes ignored.
fn scan_flat(text: &str) -> Option<(&'static Entry, String)> {
    let mut words = Vec::new();
    let mut found = None;
    let mut word = String::new();
    let finish = |word: &mut String, words: &mut Vec<String>| {
        if !word.is_empty() {
            words.push(std::mem::take(word));
        }
    };
    for c in text.chars() {
        if is_separator(c) {
            finish(&mut word, &mut words);
            if ends_command(c) {
                found = found.or_else(|| match_words(&words));
                words.clear();
            }
        } else {
            word.push(c);
        }
    }
    finish(&mut word, &mut words);
    found.or_else(|| match_words(&words))
}

/// The words of each command in `text`, or `None` for a quote that is never closed.
fn split(text: &str) -> Option<Split> {
    let mut split = Split {
        commands: Vec::new(),
        nested: Vec::new(),
    };
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut started = false; // a word has begun, which `''` alone counts as
    let mut marked = false; // the word had a quote or an escape in it
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            // `$'…'` and `$"…"` are quotes in bash, so `$'git' push` runs `git push`: the `$` is not a letter of
            // the word. (Escapes inside `$'…'` such as `\x67` are not decoded; the sandbox is the wall for those.)
            '$' if matches!(chars.peek(), Some('\'' | '"')) => {}
            '\'' => {
                started = true;
                marked = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        inner => word.push(inner),
                    }
                }
            }
            '"' => {
                started = true;
                marked = true;
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => match chars.next()? {
                            escaped @ ('"' | '\\' | '$' | '`') => word.push(escaped),
                            '\n' => {}
                            other => {
                                word.push('\\');
                                word.push(other);
                            }
                        },
                        inner => word.push(inner),
                    }
                }
            }
            '\\' => match chars.next() {
                // A backslash before a newline joins the lines; at the very end it is nothing.
                Some('\n') | None => {}
                Some(escaped) => {
                    started = true;
                    marked = true;
                    word.push(escaped);
                }
            },
            c if is_separator(c) => {
                end_word(&mut split, &mut words, &mut word, &mut started, &mut marked);
                if ends_command(c) && !words.is_empty() {
                    split.commands.push(std::mem::take(&mut words));
                }
            }
            c => {
                started = true;
                word.push(c);
            }
        }
    }
    end_word(&mut split, &mut words, &mut word, &mut started, &mut marked);
    if !words.is_empty() {
        split.commands.push(words);
    }
    Some(split)
}

fn end_word(
    split: &mut Split,
    words: &mut Vec<String>,
    word: &mut String,
    started: &mut bool,
    marked: &mut bool,
) {
    if *started {
        if *marked && word.chars().any(is_separator) {
            split.nested.push(word.clone());
        }
        words.push(std::mem::take(word));
    }
    *started = false;
    *marked = false;
}

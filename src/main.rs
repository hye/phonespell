#![cfg_attr(feature="clippy", feature(plugin))]
#![cfg_attr(feature="clippy", plugin(clippy))]

/// Finds possible words that can be made from a phone number.
/// Generates all possible letter combos, and searches the `words` file
/// for combos that contain words.
/// -Christopher Welborn 5-19-15
/// Copyright (C) 2015 Christopher Welborn
///
/// This program is free software; you can redistribute it and/or modify
/// it under the terms of the GNU General Public License as published by
/// the Free Software Foundation; either version 2 of the License, or
/// (at your option) any later version.
///
/// This program is distributed in the hope that it will be useful,
/// but WITHOUT ANY WARRANTY; without even the implied warranty of
/// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
/// GNU General Public License for more details.
///
/// You should have received a copy of the GNU General Public License along
/// with this program; if not, write to the Free Software Foundation, Inc.,
/// 51 Franklin Street, Fifth Floor, Boston, MA 02110-1301 USA.

extern crate serde;
extern crate serde_yaml;

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::{env, error, fmt};
use std::fs::{read_link, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

const VERSION: &'static str = concat!(
    "PhoneWords v. ", env!("CARGO_PKG_VERSION")
);
const HELP: &'static str = "
    Usage:
        phonewords -h | -v
        phonewords <number> [options]

    Options:
        number                  : Phone number to check.
        -h,--help               : Show this message.
        -q,--quiet              : Only print results.
        -v,--version            : Show version and exit.
        -p,--prefer-extra       : Show results containing extra words at the top.
        -c,--count <count>      : Show only top <count> results with different structures.

    Configuration:
        Place a 'phonewords.yaml' file next to the executable to configure:
          banned_words  : List of words to exclude from results.
          extra_words   : List of extra words to check (added to dictionary).

    Environment Variables:
        PHONEWORDS_BANNED_WORDS : Comma-separated words to ban (merged with config).
        PHONEWORDS_EXTRA_WORDS  : Comma-separated words to add (merged with config).

    Exit status is 1 on error, 2 if no matches were found, and 0 on success.
    ";

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut number = None;
    let mut quiet = false;
    let mut prefer_extra = false;
    let mut count = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!("{}\n{}", VERSION, HELP);
                return;
            }
            "-v" | "--version" => {
                println!("{}", VERSION);
                return;
            }
            "-q" | "--quiet" => {
                quiet = true;
            }
            "-p" | "--prefer-extra" => {
                prefer_extra = true;
            }
            "-c" | "--count" => {
                if i + 1 < args.len() {
                    match args[i + 1].parse::<usize>() {
                        Ok(num) => {
                            count = Some(num);
                            i += 1;
                        }
                        Err(_) => {
                            print_usage("Invalid count value. Expected an integer.");
                            return;
                        }
                    }
                } else {
                    print_usage("Missing value for -c/--count option.");
                    return;
                }
            }
            val => {
                if val.starts_with('-') {
                    print_usage(&format!("Unknown option: {}", val));
                    return;
                } else {
                    if number.is_some() {
                        print_usage("Multiple phone numbers specified.");
                        return;
                    }
                    number = Some(val.to_string());
                }
            }
        }
        i += 1;
    }

    let phone_number = match number {
        Some(n) => n,
        None => {
            print_usage("No phone number specified.");
            return;
        }
    };

    let wordpath = match get_wordfile_path() {
        Err(e) => {
            fail_msg(&format!("Unable to get word file path: {}", e));
            return;
        },
        Ok(p) => p
    };

    let config = load_config(quiet);

    match check_number(&phone_number, &wordpath, quiet, &config, prefer_extra, count) {
        Err(err) => {
            fail_msg(&err.to_string());
            return;
        },
        Ok(exitcode) => {
            std::process::exit(exitcode);
        },
    }
}



#[derive(Clone, Debug)]
enum Segment {
    Word(String),
    Digit(char),
}

struct SpellingResult {
    formatted: String,
    structure: Vec<(bool, usize)>, // (is_word, length)
    contains_extra: bool,
}

fn process_spelling(path: &[Segment], extra_words: &HashSet<String>) -> SpellingResult {
    let mut merged_parts = Vec::new();
    let mut structure = Vec::new();
    let mut current_digits = String::new();
    let mut contains_extra = false;

    for segment in path {
        match segment {
            Segment::Digit(c) => {
                current_digits.push(*c);
            }
            Segment::Word(word) => {
                if !current_digits.is_empty() {
                    structure.push((false, current_digits.len()));
                    merged_parts.push(current_digits.clone());
                    current_digits.clear();
                }
                structure.push((true, word.len()));
                merged_parts.push(word.clone());
                if extra_words.contains(&word.to_lowercase()) {
                    contains_extra = true;
                }
            }
        }
    }
    if !current_digits.is_empty() {
        structure.push((false, current_digits.len()));
        merged_parts.push(current_digits);
    }

    SpellingResult {
        formatted: merged_parts.join(" "),
        structure,
        contains_extra,
    }
}

/// Check a number for matches,
//  print optional status and matches as they are found.
fn check_number(
    number: &str,
    wordfile: &Path,
    quiet: bool,
    config: &Config,
    prefer_extra: bool,
    count: Option<usize>,
) -> Result<i32, Error> {

    // Optional status printer.
    let status = |msg: &String| {
        if !quiet {
            println!("{}", msg);
        }
    };

    // Clean the input: keep only digit characters.
    let usenumber: String = number.chars().filter(|c| c.is_digit(10)).collect();
    if usenumber.is_empty() {
        return Err(Error::NotANumber(' '));
    }

    status(&format!("\n Checking: {}", usenumber));

    // Load word file for iteration
    let wordreader = BufReader::new(
        try!(File::open(wordfile).map_err(
            |err| Error::Io(Some(wordfile.into()), err)
        ))
    );
    status(&format!("Word File: {}\n", wordfile.display()));

    if !config.banned_words.is_empty() {
        status(&format!("   Banned: {} word(s)", config.banned_words.len()));
    }
    if !config.extra_words.is_empty() {
        status(&format!("    Extra: {} word(s)", config.extra_words.len()));
    }

    let is_banned = |w: &str| -> bool {
        config.banned_words.contains(&w.to_lowercase())
    };

    // Pre-group dictionary words by their digit representations.
    let mut word_map = HashMap::new();
    let mut wordcnt = 0usize;

    for tryword in wordreader.lines() {
        let word = try!(tryword);
        if !is_banned(&word) {
            let digits = word_to_digits(&word);
            if digits.len() >= 2 {
                wordcnt += 1;
                word_map.entry(digits).or_insert_with(Vec::new).push(word);
            }
        }
    }

    // Add extra words from configuration
    for word in &config.extra_words {
        if !is_banned(word) {
            let digits = word_to_digits(word);
            if digits.len() >= 2 {
                let entry = word_map.entry(digits).or_insert_with(Vec::new);
                if !entry.contains(word) {
                    wordcnt += 1;
                    entry.push(word.clone());
                }
            }
        }
    }

    // Recursively find all valid segmentations/spellings.
    let mut results = Vec::new();
    let mut current_path = Vec::new();
    let extra_words_set: HashSet<String> = config.extra_words.iter().cloned().collect();
    translate(&usenumber, 0, false, &mut current_path, &mut results, &word_map, &extra_words_set);

    if prefer_extra {
        results.sort_by(|a, b| b.contains_extra.cmp(&a.contains_extra));
    }

    let final_results = if let Some(limit) = count {
        let mut seen_structures = HashSet::new();
        let mut filtered = Vec::new();
        for res in results {
            if !seen_structures.contains(&res.structure) {
                seen_structures.insert(res.structure.clone());
                filtered.push(res);
                if filtered.len() == limit {
                    break;
                }
            }
        }
        filtered
    } else {
        results
    };

    let matchcnt = final_results.len();
    for res in &final_results {
        println!("{}", res.formatted);
    }

    // Format final status messages.
    let pluralmatches = if matchcnt == 1 {"match"} else {"matches"};
    let pluralwords = if wordcnt == 1  {"word"} else {"words"};

    status(&format!(
        "\nFound {mcnt} {mplural} against {wcnt} {wplural}.",
        mcnt=matchcnt,
        mplural=pluralmatches,
        wcnt=wordcnt,
        wplural=pluralwords
    ));
    let exitcode = match matchcnt {
        0 => 2,
        _ => 0
    };
    Ok(exitcode)
}

/// Print a failure message and set the exit code to 1.
fn fail_msg(msg: &str) {
    println!("\n{}\n", msg);
    std::process::exit(1);
}

/// Print usage string, with an reason for printing it.
fn print_usage(reason: &str) {
    println!("\n{}\n\n{}\n{}", reason, VERSION, HELP);
    std::process::exit(1);
}

/// Convert a word to its digit representation based on standard telephone keypad.
fn word_to_digits(word: &str) -> String {
    word.chars().filter_map(|c| {
        match c.to_ascii_lowercase() {
            'a' | 'b' | 'c' => Some('2'),
            'd' | 'e' | 'f' => Some('3'),
            'g' | 'h' | 'i' => Some('4'),
            'j' | 'k' | 'l' => Some('5'),
            'm' | 'n' | 'o' => Some('6'),
            'p' | 'q' | 'r' | 's' => Some('7'),
            't' | 'u' | 'v' => Some('8'),
            'w' | 'x' | 'y' | 'z' => Some('9'),
            _ => None,
        }
    }).collect()
}

/// Recursive backtracking to find all valid phone spellings.
fn translate(
    digits: &str,
    start_idx: usize,
    prev_was_digit_2_9: bool,
    current_path: &mut Vec<Segment>,
    results: &mut Vec<SpellingResult>,
    word_map: &HashMap<String, Vec<String>>,
    extra_words: &HashSet<String>,
) {
    if start_idx == digits.len() {
        results.push(process_spelling(current_path, extra_words));
        return;
    }

    // 1. Try to match a word from the dictionary.
    for len in 2..=(digits.len() - start_idx) {
        let sub_digits = &digits[start_idx..start_idx + len];
        if let Some(words) = word_map.get(sub_digits) {
            for word in words {
                current_path.push(Segment::Word(word.clone()));
                translate(digits, start_idx + len, false, current_path, results, word_map, extra_words);
                current_path.pop();
            }
        }
    }

    // 2. Try to match a single digit.
    let c = digits.chars().nth(start_idx).unwrap();
    if c == '0' || c == '1' {
        current_path.push(Segment::Digit(c));
        translate(digits, start_idx + 1, false, current_path, results, word_map, extra_words);
        current_path.pop();
    } else {
        // Digits 2-9 can only be placed as digits if the previous segment was not a 2-9 digit.
        if !prev_was_digit_2_9 {
            current_path.push(Segment::Digit(c));
            translate(digits, start_idx + 1, true, current_path, results, word_map, extra_words);
            current_path.pop();
        }
    }
}

/// Return this executable's parent directory.
fn get_exe_parent() -> io::Result<PathBuf> {
    let mut exepath = try!(env::current_exe());
    exepath.pop();
    Ok(exepath)
}

/// Return the word-file path. Checks for 'words' first, then 'words.txt' next to the executable.
fn get_wordfile_path() -> io::Result<PathBuf> {
    let mut exeparent = try!(get_exe_parent());
    exeparent.push("words");
    if exeparent.exists() {
        read_link(&exeparent).or(Ok(exeparent))
    } else {
        exeparent.pop();
        exeparent.push("words.txt");
        read_link(&exeparent).or(Ok(exeparent))
    }
}

/// Configuration loaded from phonewords.yaml and/or environment variables.
#[derive(Debug, Deserialize)]
struct Config {
    #[serde(default)]
    banned_words: HashSet<String>,
    #[serde(default)]
    extra_words: Vec<String>,
}

impl Config {
    fn new() -> Config {
        Config {
            banned_words: HashSet::new(),
            extra_words: Vec::new(),
        }
    }
}

/// Load configuration from phonewords.yaml (next to executable) and
/// environment variables. Env vars are merged with file config.
/// Returns a default (empty) config if no file or env vars are found.
fn load_config(quiet: bool) -> Config {
    let status = |msg: &str| {
        if !quiet {
            println!("{}", msg);
        }
    };

    // Try to find phonewords.yaml next to the executable.
    let config_path = get_exe_parent()
        .map(|mut p| { p.push("phonewords.yaml"); p })
        .ok();

    let mut config = match config_path {
        Some(ref path) if path.exists() => {
            match File::open(path) {
                Ok(file) => {
                    match serde_yaml::from_reader::<_, Config>(file) {
                        Ok(c) => {
                            status(&format!("  Config: {}", path.display()));
                            c
                        },
                        Err(e) => {
                            status(&format!(
                                "Warning: Failed to parse {}: {}",
                                path.display(), e
                            ));
                            Config::new()
                        }
                    }
                },
                Err(e) => {
                    status(&format!(
                        "Warning: Failed to open {}: {}",
                        path.display(), e
                    ));
                    Config::new()
                }
            }
        },
        _ => Config::new()
    };

    // Merge environment variables (comma-separated lists).
    if let Ok(val) = env::var("PHONEWORDS_BANNED_WORDS") {
        for word in val.split(',') {
            let trimmed = word.trim().to_lowercase();
            if !trimmed.is_empty() {
                config.banned_words.insert(trimmed);
            }
        }
    }
    if let Ok(val) = env::var("PHONEWORDS_EXTRA_WORDS") {
        for word in val.split(',') {
            let trimmed = word.trim().to_lowercase();
            if !trimmed.is_empty() {
                config.extra_words.push(trimmed);
            }
        }
    }

    // Normalize: lowercase all values for case-insensitive matching.
    config.banned_words = config.banned_words
        .into_iter()
        .map(|w| w.to_lowercase())
        .collect();
    config.extra_words = config.extra_words
        .iter()
        .map(|w| w.to_lowercase())
        .collect();

    // Remove any extra words that are also banned.
    {
        let banned = &config.banned_words;
        config.extra_words.retain(|w| !banned.contains(w));
    }

    config
}

#[derive(Debug)]
enum Error {
    Io(Option<PathBuf>, io::Error),
    NotANumber(char),
}

impl error::Error for Error {
    fn description(&self) -> &str {
        match *self {
            Error::Io(..) => "IO error",
            Error::NotANumber(_) => "Not a number",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            Error::Io(ref file, ref err) => {
                match *file {
                    Some(ref file) => {
                        write!(fmt,
                            "Io error: {}, file: {}", err, file.display())
                    },
                    None => write!(fmt, "Io error: {}", err)
                }
            },
            Error::NotANumber(num) => {
                write!(fmt,
                    "Error while generating letter combos, not a number: {}",
                    num)
            }
        }
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Error {
        Error::Io(None, err)
    }
}

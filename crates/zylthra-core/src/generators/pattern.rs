use rand::RngExt;
use rand_chacha::ChaCha8Rng;

use crate::error::{Result, ZylthraError};

const MAX_PATTERN_LEN: usize = 512;
const MAX_QUANTIFIER: usize = 32;
const MAX_NESTING: usize = 8;
const MAX_OUTPUT_LEN: usize = 1024;
const MAX_EMIT_STEPS: usize = 4096;
const MAX_CHAR_RANGE: usize = 256;

#[derive(Debug, Clone)]
enum Node {
    Literal(char),
    CharClass(Vec<char>),
    Sequence(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: usize,
        max: usize,
    },
}

/// Validate a bounded regex pattern for safe, linear-time, ReDoS-proof synthesis.
pub fn validate_pattern(pattern: &str) -> Result<()> {
    let _ = parse_pattern(pattern)?;
    Ok(())
}

fn max_possible_len(node: &Node) -> usize {
    match node {
        Node::Literal(_) => 1,
        Node::CharClass(c) => usize::from(!c.is_empty()),
        Node::Sequence(nodes) => nodes
            .iter()
            .fold(0usize, |acc, n| acc.saturating_add(max_possible_len(n))),
        Node::Alt(branches) => branches.iter().map(max_possible_len).max().unwrap_or(0),
        Node::Repeat { node, max, .. } => max_possible_len(node).saturating_mul(*max),
    }
}

/// Generate a synthetic string matching a safe bounded regex pattern.
pub fn generate_from_pattern(pattern: &str, rng: &mut ChaCha8Rng) -> Result<String> {
    let ast = parse_pattern(pattern)?;
    let mut out = String::new();
    let mut steps = 0usize;
    emit(&ast, rng, &mut out, &mut steps)?;
    Ok(out)
}

fn emit(node: &Node, rng: &mut ChaCha8Rng, out: &mut String, steps: &mut usize) -> Result<()> {
    *steps += 1;
    if *steps > MAX_EMIT_STEPS || out.chars().count() > MAX_OUTPUT_LEN {
        return Err(ZylthraError::Pattern(format!(
            "pattern expansion exceeded safety bound ({MAX_OUTPUT_LEN} chars)"
        )));
    }
    match node {
        Node::Literal(c) => out.push(*c),
        Node::CharClass(chars) => {
            if !chars.is_empty() {
                out.push(chars[rng.random_range(0..chars.len())]);
            }
        }
        Node::Sequence(nodes) => {
            for n in nodes {
                emit(n, rng, out, steps)?;
            }
        }
        Node::Alt(branches) => {
            if !branches.is_empty() {
                let idx = rng.random_range(0..branches.len());
                emit(&branches[idx], rng, out, steps)?;
            }
        }
        Node::Repeat { node, min, max } => {
            let count = if min == max {
                *min
            } else {
                rng.random_range(*min..=*max)
            };
            for _ in 0..count {
                emit(node, rng, out, steps)?;
            }
        }
    }
    Ok(())
}

fn parse_pattern(pattern: &str) -> Result<Node> {
    if pattern.is_empty() {
        return Err(ZylthraError::Pattern(
            "regex pattern cannot be empty".into(),
        ));
    }
    if pattern.chars().count() > MAX_PATTERN_LEN {
        return Err(ZylthraError::Pattern(format!(
            "regex pattern exceeds {MAX_PATTERN_LEN} characters"
        )));
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut pos = 0;
    let node = parse_alt(&chars, &mut pos, 0)?;
    if pos != chars.len() {
        return Err(ZylthraError::Pattern(format!(
            "unexpected character '{}' at position {pos}",
            chars[pos]
        )));
    }
    if max_possible_len(&node) > MAX_OUTPUT_LEN {
        return Err(ZylthraError::Pattern(format!(
            "pattern maximum output length exceeds {MAX_OUTPUT_LEN} characters"
        )));
    }
    Ok(node)
}

fn parse_alt(chars: &[char], pos: &mut usize, depth: usize) -> Result<Node> {
    if depth > MAX_NESTING {
        return Err(ZylthraError::Pattern(format!(
            "group nesting exceeds maximum depth {MAX_NESTING}"
        )));
    }
    let mut branches = vec![parse_seq(chars, pos, depth)?];
    while *pos < chars.len() && chars[*pos] == '|' {
        *pos += 1;
        branches.push(parse_seq(chars, pos, depth)?);
    }
    if branches.len() == 1 {
        Ok(branches.remove(0))
    } else {
        Ok(Node::Alt(branches))
    }
}

fn parse_seq(chars: &[char], pos: &mut usize, depth: usize) -> Result<Node> {
    let mut nodes = Vec::new();
    while *pos < chars.len() {
        let ch = chars[*pos];
        if ch == ')' || ch == '|' {
            break;
        }
        if ch == '^' || ch == '$' {
            *pos += 1;
            continue;
        }
        let atom = parse_atom(chars, pos, depth)?;
        let quantified = parse_quantifier(chars, pos, atom)?;
        nodes.push(quantified);
    }
    Ok(Node::Sequence(nodes))
}

fn parse_atom(chars: &[char], pos: &mut usize, depth: usize) -> Result<Node> {
    let ch = chars[*pos];
    match ch {
        '(' => {
            *pos += 1;
            // Reject lookarounds and unsupported group flags (?= / (?! / (?< / (?
            if *pos < chars.len() && chars[*pos] == '?' && chars.get(*pos + 1) != Some(&':') {
                return Err(ZylthraError::Pattern(
                    "lookarounds and inline flags are not supported in bounded regex synthesis"
                        .into(),
                ));
            }
            if *pos + 1 < chars.len() && chars[*pos] == '?' && chars[*pos + 1] == ':' {
                *pos += 2;
            }
            let inner = parse_alt(chars, pos, depth + 1)?;
            if *pos >= chars.len() || chars[*pos] != ')' {
                return Err(ZylthraError::Pattern("unclosed '(' group".into()));
            }
            *pos += 1;
            Ok(inner)
        }
        '[' => parse_char_class(chars, pos),
        '\\' => {
            *pos += 1;
            if *pos >= chars.len() {
                return Err(ZylthraError::Pattern("trailing backslash".into()));
            }
            let esc = chars[*pos];
            *pos += 1;
            match esc {
                'd' => Ok(Node::CharClass(('0'..='9').collect())),
                'w' => {
                    let mut v: Vec<char> = ('a'..='z').collect();
                    v.extend('A'..='Z');
                    v.extend('0'..='9');
                    v.push('_');
                    Ok(Node::CharClass(v))
                }
                's' => Ok(Node::Literal(' ')),
                '1'..='9' => Err(ZylthraError::Pattern(
                    "backreferences are not supported in bounded regex synthesis".into(),
                )),
                other => Ok(Node::Literal(other)),
            }
        }
        '.' => {
            *pos += 1;
            let mut v: Vec<char> = ('a'..='z').collect();
            v.extend('A'..='Z');
            v.extend('0'..='9');
            Ok(Node::CharClass(v))
        }
        '*' | '+' | '?' | '{' => Err(ZylthraError::Pattern(format!(
            "quantifier '{ch}' without preceding atom"
        ))),
        _ => {
            *pos += 1;
            Ok(Node::Literal(ch))
        }
    }
}

fn parse_char_class(chars: &[char], pos: &mut usize) -> Result<Node> {
    *pos += 1; // skip '['
    if *pos < chars.len() && chars[*pos] == '^' {
        return Err(ZylthraError::Pattern(
            "negated character classes [^...] are not supported".into(),
        ));
    }
    let mut set = Vec::new();
    while *pos < chars.len() && chars[*pos] != ']' {
        if chars[*pos] == '\\' && *pos + 1 < chars.len() {
            *pos += 2;
            match chars[*pos - 1] {
                'd' => {
                    set.extend('0'..='9');
                    continue;
                }
                'w' => {
                    set.extend('a'..='z');
                    set.extend('A'..='Z');
                    set.extend('0'..='9');
                    set.push('_');
                    continue;
                }
                's' => {
                    set.push(' ');
                    continue;
                }
                esc => {
                    set.push(esc);
                    continue;
                }
            }
        }
        let c = chars[*pos];
        *pos += 1;
        if *pos + 1 < chars.len() && chars[*pos] == '-' && chars[*pos + 1] != ']' {
            *pos += 1; // skip '-'
            let end = chars[*pos];
            *pos += 1;
            if c > end {
                return Err(ZylthraError::Pattern(format!(
                    "invalid character range '{c}-{end}'"
                )));
            }
            let span = (end as u32).saturating_sub(c as u32) as usize + 1;
            if span > MAX_CHAR_RANGE {
                return Err(ZylthraError::Pattern(format!(
                    "character range exceeds maximum span of {MAX_CHAR_RANGE}"
                )));
            }
            for ch in c..=end {
                set.push(ch);
            }
        } else {
            set.push(c);
        }
    }
    if *pos >= chars.len() || chars[*pos] != ']' {
        return Err(ZylthraError::Pattern("unclosed '[' character class".into()));
    }
    *pos += 1;
    if set.is_empty() {
        return Err(ZylthraError::Pattern("empty character class '[]'".into()));
    }
    Ok(Node::CharClass(set))
}

fn parse_quantifier(chars: &[char], pos: &mut usize, atom: Node) -> Result<Node> {
    if *pos >= chars.len() {
        return Ok(atom);
    }
    match chars[*pos] {
        '?' => {
            *pos += 1;
            Ok(Node::Repeat {
                node: Box::new(atom),
                min: 0,
                max: 1,
            })
        }
        '*' => {
            *pos += 1;
            Ok(Node::Repeat {
                node: Box::new(atom),
                min: 0,
                max: 6,
            })
        }
        '+' => {
            *pos += 1;
            Ok(Node::Repeat {
                node: Box::new(atom),
                min: 1,
                max: 6,
            })
        }
        '{' => {
            *pos += 1;
            let start_pos = *pos;
            while *pos < chars.len() && chars[*pos].is_ascii_digit() {
                *pos += 1;
            }
            let min_str: String = chars[start_pos..*pos].iter().collect();
            let min: usize = min_str
                .parse()
                .map_err(|_| ZylthraError::Pattern("invalid quantifier lower bound".into()))?;
            let max = if *pos < chars.len() && chars[*pos] == ',' {
                *pos += 1;
                let max_start = *pos;
                while *pos < chars.len() && chars[*pos].is_ascii_digit() {
                    *pos += 1;
                }
                if max_start == *pos {
                    min.saturating_add(6).min(MAX_QUANTIFIER)
                } else {
                    let max_str: String = chars[max_start..*pos].iter().collect();
                    max_str.parse().map_err(|_| {
                        ZylthraError::Pattern("invalid quantifier upper bound".into())
                    })?
                }
            } else {
                min
            };
            if *pos >= chars.len() || chars[*pos] != '}' {
                return Err(ZylthraError::Pattern("unclosed '{' quantifier".into()));
            }
            *pos += 1;
            if min > max {
                return Err(ZylthraError::Pattern(format!(
                    "quantifier min ({min}) > max ({max})"
                )));
            }
            if max > MAX_QUANTIFIER {
                return Err(ZylthraError::Pattern(format!(
                    "quantifier upper bound ({max}) exceeds safety cap ({MAX_QUANTIFIER})"
                )));
            }
            Ok(Node::Repeat {
                node: Box::new(atom),
                min,
                max,
            })
        }
        _ => Ok(atom),
    }
}
